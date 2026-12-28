use crate::app::{ColkeApp, PackageFilter, PackageSort, PendingActionModal};
use crate::i18n::tr;
use crate::models::{DebloatAction, PackageCategory, SafetyTier, format_bytes};
use crate::ui::{badge, card_frame, primary_button, safety_badge};
use egui::{CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use egui_extras::{Column, TableBuilder};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Manajemen Paket & Manual Debloat",
                    "Package Manager & Manual Debloat",
                ))
                .size(19.0)
                .strong(),
            );
            ui.label(
                RichText::new(tr(
                    lang,
                    "Paket kritis penyebab bootloop otomatis dikunci. Hover pada paket untuk deskripsi lengkap.",
                    "Bootloop-critical packages are automatically locked. Hover over any row for full details.",
                ))
                .size(12.0)
                .color(c.muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.checkbox(
                &mut app.hide_overlays_and_apex,
                tr(lang, "Sembunyikan Overlay/APEX", "Hide Overlay/APEX"),
            );
            egui::ComboBox::from_id_salt("pkg_sort_combo")
                .width(155.0)
                .selected_text(format!(
                    "{}: {}",
                    tr(lang, "Urut", "Sort"),
                    app.package_sort.label(lang)
                ))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut app.package_sort,
                        PackageSort::Safety,
                        PackageSort::Safety.label(lang),
                    );
                    ui.selectable_value(
                        &mut app.package_sort,
                        PackageSort::Largest,
                        PackageSort::Largest.label(lang),
                    );
                    ui.selectable_value(
                        &mut app.package_sort,
                        PackageSort::NameAsc,
                        PackageSort::NameAsc.label(lang),
                    );
                    ui.selectable_value(
                        &mut app.package_sort,
                        PackageSort::MostUsed,
                        PackageSort::MostUsed.label(lang),
                    );
                    ui.selectable_value(
                        &mut app.package_sort,
                        PackageSort::LeastUsed,
                        PackageSort::LeastUsed.label(lang),
                    );
                });
        });
    });

    if app.active_device_info.is_none() {
        ui.add_space(10.0);
        card_frame(&c).show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Sambungkan HP Android dan selesaikan Quick Debloat Wizard di atas untuk melihat daftar paket.",
                    "Connect an Android phone and finish the Quick Debloat Wizard above to inspect packages.",
                ))
                .color(c.text_secondary),
            );
        });
        return;
    }

    ui.add_space(8.0);

    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.search_query)
                        .desired_width(240.0)
                        .hint_text(tr(
                            lang,
                            "Cari paket, nama app, GetApps...",
                            "Search package, app label, GetApps...",
                        )),
                );
                if !app.search_query.is_empty() && ui.small_button("✕").clicked() {
                    app.search_query.clear();
                }

                ui.separator();

                let game_n = app
                    .packages
                    .iter()
                    .filter(|p| p.is_installed_u0 && p.is_game_detected())
                    .count();
                let safe_n = app
                    .packages
                    .iter()
                    .filter(|p| {
                        p.is_installed_u0
                            && matches!(
                                p.effective_safety(),
                                SafetyTier::Safe | SafetyTier::Recommended
                            )
                    })
                    .count();

                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::All,
                    tr(lang, "Semua", "All"),
                );
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::GamesAndAuto,
                    format!("Game ({game_n})"),
                );
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::SafeBloat,
                    format!("{} ({safe_n})", tr(lang, "Bloat Aman", "Safe Bloat")),
                );
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::Caution,
                    tr(lang, "Hati-hati", "Caution"),
                );
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::System,
                    tr(lang, "Sistem", "System"),
                );
                ui.selectable_value(&mut app.package_filter, PackageFilter::ThirdParty, "User");
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::DebloatedOrDisabled,
                    tr(lang, "Terdebloat", "Removed"),
                );
                ui.selectable_value(
                    &mut app.package_filter,
                    PackageFilter::Selected,
                    format!(
                        "{} ({})",
                        tr(lang, "Terpilih", "Selected"),
                        app.selected_packages.len()
                    ),
                );
            });
        });

    ui.add_space(6.0);

    let q = app.search_query.trim().to_lowercase();
    let mut visible_indices: Vec<usize> = app
        .packages
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if app.hide_overlays_and_apex && p.is_overlay_or_apex() {
                return false;
            }
            let matches_filter = match app.package_filter {
                PackageFilter::All => p.is_installed_u0,
                PackageFilter::GamesAndAuto => p.is_installed_u0 && p.is_game_detected(),
                PackageFilter::SafeBloat => {
                    p.is_installed_u0
                        && matches!(
                            p.effective_safety(),
                            SafetyTier::Safe | SafetyTier::Recommended
                        )
                }
                PackageFilter::Caution => {
                    p.is_installed_u0 && p.effective_safety() == SafetyTier::Caution
                }
                PackageFilter::System => p.is_installed_u0 && p.is_system,
                PackageFilter::ThirdParty => p.is_installed_u0 && !p.is_system,
                PackageFilter::DebloatedOrDisabled => !p.is_installed_u0 || p.is_disabled,
                PackageFilter::Selected => app.selected_packages.contains(&p.package_name),
            };
            if !matches_filter {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            p.package_name.to_lowercase().contains(&q)
                || p.display_label().to_lowercase().contains(&q)
                || p.description().to_lowercase().contains(&q)
                || p.installer
                    .as_deref()
                    .map(|i| i.to_lowercase().contains(&q))
                    .unwrap_or(false)
        })
        .map(|(idx, _)| idx)
        .collect();

    match app.package_sort {
        PackageSort::Safety => {}
        PackageSort::Largest => {
            visible_indices.sort_by(|&a, &b| {
                app.packages[b]
                    .apk_size_bytes
                    .cmp(&app.packages[a].apk_size_bytes)
                    .then_with(|| {
                        app.packages[a]
                            .package_name
                            .cmp(&app.packages[b].package_name)
                    })
            });
        }
        PackageSort::NameAsc => {
            visible_indices.sort_by(|&a, &b| {
                app.packages[a]
                    .display_label()
                    .to_lowercase()
                    .cmp(&app.packages[b].display_label().to_lowercase())
            });
        }
        PackageSort::MostUsed => {
            visible_indices.sort_by(|&a, &b| {
                app.packages[b]
                    .launch_count
                    .cmp(&app.packages[a].launch_count)
                    .then_with(|| {
                        app.packages[a]
                            .package_name
                            .cmp(&app.packages[b].package_name)
                    })
            });
        }
        PackageSort::LeastUsed => {
            visible_indices.sort_by(|&a, &b| {
                app.packages[a]
                    .launch_count
                    .cmp(&app.packages[b].launch_count)
                    .then_with(|| {
                        app.packages[a]
                            .package_name
                            .cmp(&app.packages[b].package_name)
                    })
            });
        }
    }

    let bottom_bar_h = if app.show_save_preset_bar { 96.0 } else { 54.0 };
    let table_h = (ui.available_height() - bottom_bar_h).max(160.0);

    Frame::new()
        .fill(c.bg_card_alt)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .min_scrolled_height(table_h)
                .max_scroll_height(table_h)
                .column(Column::exact(36.0))
                .column(Column::remainder().at_least(235.0))
                .column(Column::initial(114.0).at_least(92.0))
                .column(Column::initial(118.0).at_least(96.0))
                .column(Column::initial(82.0).at_least(68.0))
                .column(Column::initial(140.0).at_least(114.0))
                .column(Column::initial(88.0).at_least(74.0))
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        ui.label(RichText::new("✓").size(11.0).color(c.muted));
                    });
                    header.col(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                tr(lang, "Aplikasi & Paket", "App & Package"),
                                visible_indices.len()
                            ))
                            .size(11.5)
                            .strong()
                            .color(c.text_secondary),
                        );
                    });
                    header.col(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Keamanan", "Safety"))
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
                    header.col(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Sumber & Usage", "Source & Usage"))
                                .size(11.5)
                                .strong()
                                .color(c.text_secondary),
                        );
                    });
                    header.col(|ui| {
                        ui.label(
                            RichText::new("Status")
                                .size(11.5)
                                .strong()
                                .color(c.text_secondary),
                        );
                    });
                })
                .body(|body| {
                    body.rows(44.0, visible_indices.len(), |mut row| {
                        let pkg = &app.packages[visible_indices[row.index()]];
                        let pkg_name = pkg.package_name.clone();
                        let safety = pkg.effective_safety();
                        let is_blocked = safety.is_blocked();

                        row.col(|ui| {
                            if is_blocked {
                                ui.label(RichText::new("LOCK").size(9.5).strong().color(c.red))
                                    .on_hover_text(pkg.description());
                            } else {
                                let mut checked = app.selected_packages.contains(&pkg_name);
                                if ui.checkbox(&mut checked, "").changed() {
                                    if checked {
                                        app.selected_packages.insert(pkg_name.clone());
                                    } else {
                                        app.selected_packages.remove(&pkg_name);
                                    }
                                }
                            }
                        });

                        row.col(|ui| {
                            let tip = format!("{}\nPath: {}", pkg.description(), pkg.apk_path);
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(pkg.display_label()).strong().size(12.5),
                                    )
                                    .on_hover_text(&tip);
                                    if pkg.known_meta.as_ref().map(|m| m.from_uad).unwrap_or(false)
                                    {
                                        ui.label(
                                            RichText::new("UAD").size(9.5).strong().color(c.blue),
                                        );
                                    }
                                });
                                ui.label(
                                    RichText::new(&pkg.package_name)
                                        .monospace()
                                        .size(11.0)
                                        .color(c.muted),
                                )
                                .on_hover_text(&tip);
                            });
                        });

                        row.col(|ui| {
                            safety_badge(ui, &c, safety, lang);
                        });

                        row.col(|ui| {
                            let cat = pkg.effective_category();
                            let color = match cat {
                                PackageCategory::Game => c.amber,
                                PackageCategory::AdsAndTelemetry
                                | PackageCategory::StoreAndAutoInstall => c.red,
                                _ => c.text_secondary,
                            };
                            ui.label(RichText::new(cat.label(lang)).size(11.5).color(color));
                        });

                        row.col(|ui| {
                            let sz = pkg.apk_size_bytes;
                            let sz_col = if sz >= 200 * 1024 * 1024 {
                                c.red
                            } else if sz >= 60 * 1024 * 1024 {
                                c.amber
                            } else if sz > 0 {
                                c.text_secondary
                            } else {
                                c.muted
                            };
                            ui.label(RichText::new(format_bytes(sz)).size(11.5).color(sz_col));
                        });

                        row.col(|ui| {
                            ui.vertical(|ui| {
                                let (inst_lbl, inst_col) = match pkg.installer.as_deref() {
                                    Some("com.xiaomi.mipicks") => ("GetApps (mipicks)", c.amber),
                                    Some("com.transsion.sk") => ("Palm Store", c.amber),
                                    Some("com.android.vending") => ("Play Store", c.muted),
                                    Some("com.google.android.packageinstaller") => {
                                        ("Sideload APK", c.blue)
                                    }
                                    Some(other) => (other, c.amber),
                                    None if pkg.is_system => ("System ROM", c.muted),
                                    None => ("Preinstall / Shell", c.muted),
                                };
                                ui.label(RichText::new(inst_lbl).size(11.0).color(inst_col));

                                let (u_lbl, u_col) = if pkg.launch_count >= 10 {
                                    (
                                        format!(
                                            "{}x {}",
                                            pkg.launch_count,
                                            tr(lang, "dipakai (aktif)", "launches (active)")
                                        ),
                                        c.green,
                                    )
                                } else if pkg.launch_count > 0 {
                                    (
                                        format!(
                                            "{}x {}",
                                            pkg.launch_count,
                                            tr(lang, "dipakai", "launches")
                                        ),
                                        c.blue,
                                    )
                                } else {
                                    (tr(lang, "0x dipakai", "0 launches").to_string(), c.muted)
                                };
                                ui.label(RichText::new(u_lbl).size(10.5).color(u_col));
                            });
                        });

                        row.col(|ui| {
                            let status = pkg.status_badge(lang);
                            let (fg, bg) = if !pkg.is_installed_u0 {
                                (c.red, c.red_bg)
                            } else if pkg.is_disabled {
                                (c.amber, c.amber_bg)
                            } else {
                                (c.green, c.green_bg)
                            };
                            badge(ui, status, fg, bg);
                        });
                    });
                });
        });

    ui.add_space(6.0);

    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(
            1.0,
            if app.selected_packages.is_empty() {
                c.border
            } else {
                c.border_strong
            },
        ))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let busy = app.is_busy();
            let selected_vec: Vec<String> = app.selected_packages.iter().cloned().collect();
            let sel_count = selected_vec.len();
            let sel_bytes: u64 = selected_vec
                .iter()
                .filter_map(|name| app.packages.iter().find(|p| &p.package_name == name))
                .map(|p| p.apk_size_bytes)
                .sum();
            let has_sel = sel_count > 0 && !busy;

            ui.horizontal(|ui| {
                if ui
                    .button(tr(lang, "Pilih Bloat Aman", "Select Safe Bloat"))
                    .clicked()
                {
                    for p in &app.packages {
                        if p.is_installed_u0
                            && !p.effective_safety().is_blocked()
                            && (matches!(
                                p.effective_safety(),
                                SafetyTier::Safe | SafetyTier::Recommended
                            ) || p.is_game_detected())
                        {
                            app.selected_packages.insert(p.package_name.clone());
                        }
                    }
                }
                if ui
                    .add_enabled(sel_count > 0, egui::Button::new("Reset"))
                    .clicked()
                {
                    app.selected_packages.clear();
                    app.show_save_preset_bar = false;
                }
                if ui
                    .add_enabled(sel_count > 0, egui::Button::new("+ Preset"))
                    .clicked()
                {
                    app.show_save_preset_bar = !app.show_save_preset_bar;
                }

                ui.separator();
                ui.checkbox(&mut app.dry_run, "Dry Run");
                if ui
                    .checkbox(&mut app.settings.auto_backup_apk, "APK Backup")
                    .on_hover_text(tr(
                        lang,
                        "Auto-backup file .apk sebelum uninstall aplikasi pihak ketiga.",
                        "Auto-backup .apk files before uninstalling 3rd-party apps.",
                    ))
                    .changed()
                {
                    app.persist_settings();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let size_tag = if sel_bytes > 0 {
                        format!(" • ~{}", format_bytes(sel_bytes))
                    } else {
                        String::new()
                    };
                    let main_lbl = if app.dry_run {
                        format!(
                            "{} ({sel_count}{size_tag})",
                            tr(lang, "Simulasi", "Simulate")
                        )
                    } else {
                        format!(
                            "{} ({sel_count}{size_tag})",
                            tr(lang, "Debloat Terpilih", "Debloat Selected")
                        )
                    };
                    let main_col = if app.dry_run {
                        c.accent_btn
                    } else {
                        c.danger_btn
                    };
                    if primary_button(ui, &c, &main_lbl, has_sel, main_col).clicked() {
                        app.pending_modal = Some(PendingActionModal {
                            title: tr(
                                lang,
                                "Konfirmasi Debloat (Uninstall --user 0)",
                                "Confirm Debloat (Uninstall --user 0)",
                            )
                            .into(),
                            preset_name: None,
                            action: DebloatAction::UninstallUser0,
                            packages: selected_vec.clone(),
                        });
                    }

                    if ui
                        .add_enabled(has_sel, egui::Button::new(format!("Disable ({sel_count})")))
                        .clicked()
                    {
                        app.pending_modal = Some(PendingActionModal {
                            title: tr(lang, "Konfirmasi Disable Paket", "Confirm Disable Packages")
                                .into(),
                            preset_name: None,
                            action: DebloatAction::Disable,
                            packages: selected_vec.clone(),
                        });
                    }

                    if ui
                        .add_enabled(
                            has_sel,
                            egui::Button::new(
                                RichText::new(format!("Restore ({sel_count})")).color(if has_sel {
                                    c.green
                                } else {
                                    c.muted
                                }),
                            ),
                        )
                        .clicked()
                    {
                        app.pending_modal = Some(PendingActionModal {
                            title: tr(
                                lang,
                                "Konfirmasi Restore Paket Sistem",
                                "Confirm Restore System Packages",
                            )
                            .into(),
                            preset_name: None,
                            action: DebloatAction::RestoreExisting,
                            packages: selected_vec,
                        });
                    }
                });
            });

            if app.show_save_preset_bar {
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(lang, "Nama Preset Kustom:", "Custom Preset Name:"))
                            .size(12.0)
                            .color(c.text_secondary),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.new_preset_name)
                            .desired_width(240.0)
                            .hint_text("e.g. Xiaomi Clean Work"),
                    );
                    let can_save =
                        !app.selected_packages.is_empty() && !app.new_preset_name.trim().is_empty();
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Simpan Preset", "Save Preset"),
                        can_save,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        app.create_custom_preset_from_selection();
                        app.show_save_preset_bar = false;
                    }
                    if ui.button(tr(lang, "Batal", "Cancel")).clicked() {
                        app.show_save_preset_bar = false;
                    }
                });
            }
        });
}
