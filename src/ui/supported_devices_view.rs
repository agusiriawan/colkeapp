use crate::app::ColkeApp;
use crate::i18n::tr;
use crate::supported_devices::{DeviceClassFilter, SupportedDeviceItem, VerifiedActivityFilter};
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, primary_button, section_kicker,
    subtle_card_frame, tool_icon,
};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    // Trigger one silent background Metri sync when the user opens this tab the first time.
    if !app.supported_devices_sync_started && !app.supported_devices_busy {
        app.trigger_sync_supported_devices(true);
    }

    ScrollArea::vertical()
        .id_salt("supported_devices_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Studio Header + Sync Button
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    section_kicker(
                        ui,
                        &c,
                        tr(lang, "KATALOG PERANGKAT", "DEVICE DIRECTORY"),
                        tr(
                            lang,
                            "Perangkat Didukung — HP, Tablet, STB & Car Head Unit",
                            "Supported Devices — Phone, Tablet, STB & Car Head Unit",
                        ),
                        c.accent_btn,
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Daftar Perangkat Teruji by Merek & Tipe",
                                "Verified Devices by Brand & Model",
                            ))
                            .size(20.5)
                            .strong()
                            .color(c.text),
                        );
                        if app.supported_devices.is_live {
                            let lbl = if app.supported_devices.synced_at.is_empty() {
                                tr(lang, "● Live Metri", "● Live Metri").to_string()
                            } else {
                                format!("● Live Metri ({})", app.supported_devices.synced_at)
                            };
                            badge(ui, &lbl, c.green, c.green_bg);
                        } else if app.supported_devices.from_cache {
                            badge(
                                ui,
                                tr(lang, "Cache Metri Offline", "Offline Metri Cache"),
                                c.blue,
                                c.blue_bg,
                            );
                        } else {
                            badge(
                                ui,
                                tr(lang, "Katalog Terverifikasi", "Verified Catalog"),
                                c.muted,
                                c.bg_card_alt,
                            );
                        }
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let busy = app.supported_devices_busy;
                    if primary_button(
                        ui,
                        &c,
                        if busy {
                            tr(lang, "Menyinkronkan...", "Syncing...")
                        } else {
                            tr(lang, "Sync Live Metri", "Sync Live Metri")
                        },
                        !busy,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        app.trigger_sync_supported_devices(false);
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Direktori perangkat yang telah teruji di ColkeApp — terutama yang pernah menjalankan Debloat, Tools optimasi, maupun Flash STB Armbian. Data diperbarui langsung dari telemetri anonim Metri.",
                    "Directory of devices verified in ColkeApp — highlighting real-world Debloat, optimization Tools, and Armbian STB Flash sessions. Updated live from anonymous Metri telemetry.",
                ))
                .size(12.0)
                .color(c.text_secondary),
            );

            if let Some(ref err) = app.supported_devices_error {
                ui.add_space(6.0);
                Frame::new()
                    .fill(c.amber_bg)
                    .stroke(Stroke::new(1.0, c.amber_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} {err}",
                                tr(
                                    lang,
                                    "Mode offline aktif (gagal sinkronisasi Metri):",
                                    "Offline mode active (Metri sync failed):"
                                )
                            ))
                            .size(11.5)
                            .color(c.amber),
                        );
                    });
            }

            // Active connected device highlight strip
            if let Some(ref info) = app.active_device_info {
                ui.add_space(8.0);
                Frame::new()
                    .fill(c.green_bg)
                    .stroke(Stroke::new(1.0, c.green_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            badge(
                                ui,
                                tr(lang, "TERHUBUNG SAAT INI", "CURRENTLY CONNECTED"),
                                c.green,
                                c.bg_card,
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} • {} • {}",
                                    info.friendly_title(),
                                    info.form_factor.full_label(lang),
                                    info.os_display
                                ))
                                .size(12.0)
                                .strong()
                                .color(c.text),
                            );
                        });
                    });
            }

            ui.add_space(10.0);

            // 4 Proportional KPI Summary Cards
            let sum = app.supported_devices.summary.clone();
            ui.columns(4, |cols| {
                kpi_tile(
                    &mut cols[0],
                    &c,
                    ToolIconKind::Smartphone,
                    c.accent,
                    c.bg_card_alt,
                    tr(lang, "Total Model Didukung", "Supported Models"),
                    &format!("{}", sum.total_models),
                    &format!(
                        "{} {} • {} {}",
                        sum.total_brands,
                        tr(lang, "merek", "brands"),
                        sum.live_models,
                        tr(lang, "live Metri", "live Metri")
                    ),
                );
                kpi_tile(
                    &mut cols[1],
                    &c,
                    ToolIconKind::ShieldCheck,
                    c.green,
                    c.green_bg,
                    tr(lang, "Teruji Debloat", "Debloat Verified"),
                    &format!("{}", sum.debloat_models),
                    &if sum.debloat_runs > 0 {
                        format!("{} {}", sum.debloat_runs, tr(lang, "sesi sukses", "successful runs"))
                    } else {
                        tr(lang, "HP, Tablet, STB & Car HU", "Phone, Tablet, STB & Car HU").to_string()
                    },
                );
                kpi_tile(
                    &mut cols[2],
                    &c,
                    ToolIconKind::Bolt,
                    c.blue,
                    c.blue_bg,
                    tr(lang, "Teruji Tools", "Tools Verified"),
                    &format!("{}", sum.tools_models),
                    &if sum.tools_runs > 0 {
                        format!("{} {}", sum.tools_runs, tr(lang, "sesi tools", "tools runs"))
                    } else {
                        tr(lang, "Smart Clean, Cache & APK", "Smart Clean, Cache & APK").to_string()
                    },
                );
                kpi_tile(
                    &mut cols[3],
                    &c,
                    ToolIconKind::HardDrive,
                    c.amber,
                    c.amber_bg,
                    tr(lang, "Teruji Flash & STB", "Flash & STB Ready"),
                    &format!("{}", sum.flash_models),
                    &format!(
                        "STB {} • Car HU {} • Tab {}",
                        sum.stb_count, sum.car_hu_count, sum.tablet_count
                    ),
                );
            });

            ui.add_space(10.0);

            // Unified Filter Bar (Form Factor Tabs + Activity Pills + Search + Brand Quick Chips)
            card_frame(&c).show(ui, |ui| {
                // Row 1: Device Form-Factor Segment Tabs
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &cls in DeviceClassFilter::ALL {
                        let count = app.supported_devices.class_count(cls);
                        let active = app.supported_class_filter == cls;
                        let lbl = format!("{} ({count})", cls.label(lang));
                        if segment_pill(ui, &c, &lbl, active, c.accent_btn) {
                            app.supported_class_filter = cls;
                        }
                    }
                });

                ui.add_space(8.0);

                // Row 2: Activity Pills + Search Input
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &act in VerifiedActivityFilter::ALL {
                        let active = app.supported_activity_filter == act;
                        let tint = match act {
                            VerifiedActivityFilter::Debloat => c.green,
                            VerifiedActivityFilter::Tools => c.blue,
                            VerifiedActivityFilter::Flash => c.amber,
                            VerifiedActivityFilter::All => c.accent_btn,
                        };
                        if segment_pill(ui, &c, act.label(lang), active, tint) {
                            app.supported_activity_filter = act;
                        }
                    }

                    ui.add_space(8.0);
                    let search_w = ui.available_width().clamp(160.0, 280.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.supported_devices_search)
                            .desired_width(search_w)
                            .hint_text(tr(
                                lang,
                                "Cari merek, model, codename, OS...",
                                "Search brand, model, codename, OS...",
                            )),
                    );

                    let has_filter = app.supported_class_filter != DeviceClassFilter::All
                        || app.supported_activity_filter != VerifiedActivityFilter::All
                        || !app.supported_brand_filter.is_empty()
                        || !app.supported_devices_search.trim().is_empty();
                    if has_filter
                        && ui
                            .button(tr(lang, "Reset", "Reset"))
                            .clicked()
                    {
                        app.supported_class_filter = DeviceClassFilter::All;
                        app.supported_activity_filter = VerifiedActivityFilter::All;
                        app.supported_brand_filter.clear();
                        app.supported_devices_search.clear();
                    }
                });

                // Row 3: Quick Brand Chips
                let brand_names: Vec<(String, usize)> = app
                    .supported_devices
                    .brands
                    .iter()
                    .map(|b| (b.brand.clone(), b.total_models))
                    .collect();
                if !brand_names.is_empty() {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.spacing_mut().item_spacing.y = 4.0;
                        if brand_chip(
                            ui,
                            &c,
                            tr(lang, "Semua Merek", "All Brands"),
                            app.supported_brand_filter.is_empty(),
                        ) {
                            app.supported_brand_filter.clear();
                        }
                        for (bname, count) in brand_names.iter().take(18) {
                            let active = app.supported_brand_filter.eq_ignore_ascii_case(bname);
                            let chip_lbl = format!("{bname} ({count})");
                            if brand_chip(ui, &c, &chip_lbl, active) {
                                if active {
                                    app.supported_brand_filter.clear();
                                } else {
                                    app.supported_brand_filter = bname.clone();
                                }
                            }
                        }
                    });
                }
            });

            ui.add_space(10.0);

            // Compute filtered brand groups
            let q_lower = app.supported_devices_search.trim().to_lowercase();
            let class_filter = app.supported_class_filter;
            let act_filter = app.supported_activity_filter;
            let brand_filter = app.supported_brand_filter.clone();
            let filtering = class_filter != DeviceClassFilter::All
                || act_filter != VerifiedActivityFilter::All
                || !brand_filter.is_empty()
                || !q_lower.is_empty();

            let mut visible_brands: Vec<(String, Vec<SupportedDeviceItem>)> = Vec::new();
            let mut total_matched = 0usize;
            for grp in &app.supported_devices.brands {
                if !brand_filter.is_empty() && !grp.brand.eq_ignore_ascii_case(&brand_filter) {
                    continue;
                }
                let matched: Vec<SupportedDeviceItem> = grp
                    .devices
                    .iter()
                    .filter(|d| {
                        class_filter.matches_code(&d.device_class)
                            && d.matches_activity(act_filter)
                            && d.matches_query(&q_lower)
                    })
                    .cloned()
                    .collect();
                if !matched.is_empty() {
                    total_matched += matched.len();
                    visible_brands.push((grp.brand.clone(), matched));
                }
            }

            // Results count strip
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {} {} {} {}",
                        tr(lang, "Menampilkan", "Showing"),
                        total_matched,
                        tr(lang, "model dari", "models across"),
                        visible_brands.len(),
                        tr(lang, "merek", "brands")
                    ))
                    .size(11.5)
                    .strong()
                    .color(c.muted),
                );
            });
            ui.add_space(6.0);

            if visible_brands.is_empty() {
                card_frame(&c).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Tidak ada perangkat yang cocok dengan filter saat ini.",
                                "No devices match the current filters.",
                            ))
                            .size(13.5)
                            .strong()
                            .color(c.text_secondary),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Coba reset filter atau tekan Sync Live Metri untuk memuat data terbaru.",
                                "Try resetting filters or click Sync Live Metri to load the latest catalog.",
                            ))
                            .size(11.5)
                            .color(c.muted),
                        );
                        ui.add_space(14.0);
                    });
                });
                return;
            }

            // Brand-Grouped Studio Cards
            for (idx, (brand_name, devices)) in visible_brands.iter().enumerate() {
                let deb_n = devices.iter().filter(|d| d.debloat).count();
                let tool_n = devices.iter().filter(|d| d.tools).count();
                let flash_n = devices.iter().filter(|d| d.flash).count();
                let default_open = filtering || idx < 5;

                card_frame(&c).show(ui, |ui| {
                    let header_id = ui.make_persistent_id(("supported_brand_group", brand_name));
                    egui::collapsing_header::CollapsingState::load_with_default_open(
                        ui.ctx(),
                        header_id,
                        default_open,
                    )
                    .show_header(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(brand_name)
                                    .size(15.0)
                                    .strong()
                                    .color(c.text),
                            );
                            badge(
                                ui,
                                &format!(
                                    "{} {}",
                                    devices.len(),
                                    tr(lang, "model", "models")
                                ),
                                c.text_secondary,
                                c.bg_card_alt,
                            );
                            if deb_n > 0 {
                                badge(ui, &format!("Debloat · {deb_n}"), c.green, c.green_bg);
                            }
                            if tool_n > 0 {
                                badge(ui, &format!("Tools · {tool_n}"), c.blue, c.blue_bg);
                            }
                            if flash_n > 0 {
                                badge(ui, &format!("Flash · {flash_n}"), c.amber, c.amber_bg);
                            }
                        });
                    })
                    .body(|ui| {
                        ui.add_space(6.0);
                        for dev in devices {
                            render_device_row(ui, &c, lang, dev);
                            ui.add_space(5.0);
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });
}

fn render_device_row(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: crate::i18n::Language,
    dev: &SupportedDeviceItem,
) {
    subtle_card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            // Left: Device Model + Codename + Form Factor Pill
            ui.label(RichText::new(&dev.model).size(13.0).strong().color(c.text));
            if !dev.codename.is_empty() {
                badge(ui, &dev.codename, c.muted, c.bg_card);
            }
            let (cls_fg, cls_bg) = match dev.device_class.as_str() {
                "car_hu" => (c.accent, c.bg_hover),
                "stb" => (c.amber, c.amber_bg),
                "tablet" => (c.blue, c.blue_bg),
                _ => (c.text_secondary, c.bg_card),
            };
            badge(ui, dev.class_short_label(lang), cls_fg, cls_bg);

            // Right: Verified capability pills + live badge
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if dev.from_live_metri {
                    badge(ui, "Live", c.green, c.green_bg);
                }
                if dev.flash {
                    let lbl = if dev.flash_runs > 0 {
                        format!("✓ Flash ×{}", dev.flash_runs)
                    } else {
                        "✓ Flash".to_string()
                    };
                    badge(ui, &lbl, c.amber, c.amber_bg);
                }
                if dev.tools {
                    let lbl = if dev.tools_runs > 0 {
                        format!("✓ Tools ×{}", dev.tools_runs)
                    } else {
                        "✓ Tools".to_string()
                    };
                    badge(ui, &lbl, c.blue, c.blue_bg);
                }
                if dev.debloat {
                    let lbl = if dev.debloat_runs > 0 {
                        format!("✓ Debloat ×{}", dev.debloat_runs)
                    } else {
                        "✓ Debloat".to_string()
                    };
                    badge(ui, &lbl, c.green, c.green_bg);
                }
                if !dev.debloat && !dev.tools && !dev.flash {
                    badge(
                        ui,
                        if dev.scan_supported_runs > 0 {
                            tr(lang, "✓ Siap", "✓ Ready")
                        } else {
                            tr(lang, "Terdeteksi", "Observed")
                        },
                        c.muted,
                        c.bg_card,
                    );
                }
            });
        });

        // Second compact metadata line (OS / Android + Installs)
        let mut meta_parts = Vec::new();
        if !dev.os.is_empty() {
            meta_parts.push(dev.os.clone());
        }
        if !dev.os_version.is_empty() {
            meta_parts.push(dev.os_version.clone());
        }
        if dev.unique_installs > 0 {
            meta_parts.push(format!(
                "{} {}",
                dev.unique_installs,
                tr(lang, "pengguna", "installs")
            ));
        }
        if !meta_parts.is_empty() {
            ui.add_space(2.0);
            ui.label(
                RichText::new(meta_parts.join("  •  "))
                    .size(11.0)
                    .color(c.muted),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn kpi_tile(
    ui: &mut Ui,
    c: &ThemeColors,
    icon: ToolIconKind,
    fg: egui::Color32,
    bg: egui::Color32,
    label: &str,
    value: &str,
    sub: &str,
) {
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            tool_icon(ui, icon, 32.0, fg, bg, false);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(label).size(11.0).color(c.muted));
                ui.label(RichText::new(value).size(19.0).strong().color(c.text));
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new(sub).size(10.5).color(c.text_secondary));
    });
}

fn segment_pill(
    ui: &mut Ui,
    c: &ThemeColors,
    label: &str,
    active: bool,
    active_fill: egui::Color32,
) -> bool {
    let fill = if active { active_fill } else { c.bg_card_alt };
    let text_col = if active { c.btn_on_solid } else { c.text };
    let stroke = if active {
        Stroke::new(1.0, active_fill)
    } else {
        Stroke::new(1.0, c.border)
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(text_col))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(14)),
    )
    .clicked()
}

fn brand_chip(ui: &mut Ui, c: &ThemeColors, label: &str, active: bool) -> bool {
    let fill = if active { c.accent_btn } else { c.bg_card_alt };
    let text_col = if active {
        c.btn_on_solid
    } else {
        c.text_secondary
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(10.8).color(text_col))
            .fill(fill)
            .stroke(Stroke::new(
                1.0,
                if active { c.accent_btn } else { c.border },
            ))
            .corner_radius(CornerRadius::same(12)),
    )
    .clicked()
}
