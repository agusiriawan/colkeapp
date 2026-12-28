use crate::adb::reveal_in_file_manager;
use crate::app::{ActiveTab, ColkeApp, PackageFilter, PendingActionModal, PresetFilterMode};
use crate::history::presets_export_dir;
use crate::i18n::{Language, tr};
use crate::models::{DebloatAction, Preset};
use crate::presets::export_preset_to_dir;
use crate::ui::{ThemeColors, badge, card_frame, primary_button, safety_badge, subtle_card_frame};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Quick Debloat Presets").size(19.0).strong());
            ui.label(
                RichText::new(tr(
                    lang,
                    "Preset multi-brand (Xiaomi, Samsung, Oppo/Realme, Vivo, Infinix/Tecno/Itel) dengan export/import JSON.",
                    "Multi-brand presets (Xiaomi, Samsung, Oppo/Realme, Vivo, Infinix/Tecno/Itel) with JSON sharing.",
                ))
                .size(12.0)
                .color(c.muted),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(tr(lang, "Import JSON", "Import JSON"))
                .clicked()
            {
                app.show_import_preset_bar = !app.show_import_preset_bar;
            }
            ui.checkbox(&mut app.dry_run, tr(lang, "Simulasi (Dry Run)", "Dry Run"))
                .on_hover_text(tr(
                    lang,
                    "Uji coba eksekusi tanpa mengubah apa pun di HP.",
                    "Simulate execution without modifying the device.",
                ));
        });
    });

    if app.show_import_preset_bar {
        ui.add_space(8.0);
        Frame::new()
            .fill(c.bg_card)
            .stroke(Stroke::new(1.0, c.accent))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Path file preset (.json):",
                            "Preset JSON file path:",
                        ))
                        .size(12.0)
                        .strong(),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.import_preset_path)
                            .desired_width((ui.available_width() - 250.0).max(200.0))
                            .hint_text("/path/to/colke_preset_xxx.json"),
                    );
                    let can_imp = !app.import_preset_path.trim().is_empty();
                    if primary_button(ui, &c, "Import", can_imp, c.accent_btn).clicked() {
                        app.import_preset_from_input();
                    }
                    if ui
                        .button(tr(lang, "Folder Preset", "Presets Folder"))
                        .clicked()
                    {
                        let d = presets_export_dir();
                        let _ = std::fs::create_dir_all(&d);
                        reveal_in_file_manager(&d, false);
                    }
                });
            });
    }

    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut app.preset_filter,
            PresetFilterMode::RecommendedForDevice,
            tr(lang, "Rekomendasi HP Ini", "For This Device"),
        );
        ui.selectable_value(
            &mut app.preset_filter,
            PresetFilterMode::All,
            tr(lang, "Semua Brand", "All Brands"),
        );
        ui.selectable_value(
            &mut app.preset_filter,
            PresetFilterMode::CustomOnly,
            format!(
                "{} ({})",
                tr(lang, "Preset Kustom", "Custom"),
                app.history.custom_presets.len()
            ),
        );
    });
    ui.add_space(10.0);

    let brand_key = app
        .active_device_info
        .as_ref()
        .map(|d| d.os_flavor.brand_key().to_string())
        .unwrap_or_else(|| "all".to_string());

    let filtered: Vec<Preset> = app
        .all_presets()
        .into_iter()
        .filter(|p| match app.preset_filter {
            PresetFilterMode::RecommendedForDevice => {
                brand_key == "all" || p.matches_brand(&brand_key)
            }
            PresetFilterMode::All => true,
            PresetFilterMode::CustomOnly => p.is_custom,
        })
        .collect();

    let has_device = app.active_device_info.is_some();
    let busy = app.is_busy();

    let mut action_select_in_packages: Option<Vec<String>> = None;
    let mut action_quick_debloat: Option<(String, Vec<String>)> = None;
    let mut action_delete_custom: Option<String> = None;
    let mut action_export_preset: Option<Preset> = None;

    let two_cols = ui.available_width() >= 860.0;

    ScrollArea::vertical()
        .id_salt("presets_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if filtered.is_empty() {
                card_frame(&c).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Belum ada preset di kategori ini.",
                            "No presets in this category yet.",
                        ))
                        .strong()
                        .color(c.muted),
                    );
                    ui.add_space(4.0);
                    ui.label(tr(
                        lang,
                        "Pilih paket di tab Packages lalu klik '+ Preset', atau import file JSON dari komunitas.",
                        "Select packages in the Packages tab and click '+ Preset', or import a shared JSON file.",
                    ));
                });
                return;
            }

            if two_cols {
                for pair in filtered.chunks(2) {
                    ui.columns(2, |cols| {
                        render_preset_card(
                            app,
                            &mut cols[0],
                            &c,
                            lang,
                            &pair[0],
                            has_device,
                            busy,
                            &mut action_select_in_packages,
                            &mut action_quick_debloat,
                            &mut action_delete_custom,
                            &mut action_export_preset,
                        );
                        if let Some(second) = pair.get(1) {
                            render_preset_card(
                                app,
                                &mut cols[1],
                                &c,
                                lang,
                                second,
                                has_device,
                                busy,
                                &mut action_select_in_packages,
                                &mut action_quick_debloat,
                                &mut action_delete_custom,
                                &mut action_export_preset,
                            );
                        }
                    });
                    ui.add_space(10.0);
                }
            } else {
                for preset in &filtered {
                    render_preset_card(
                        app,
                        ui,
                        &c,
                        lang,
                        preset,
                        has_device,
                        busy,
                        &mut action_select_in_packages,
                        &mut action_quick_debloat,
                        &mut action_delete_custom,
                        &mut action_export_preset,
                    );
                    ui.add_space(10.0);
                }
            }
        });

    if let Some(pkgs) = action_select_in_packages {
        app.selected_packages.clear();
        for p in pkgs {
            app.selected_packages.insert(p);
        }
        app.package_filter = PackageFilter::Selected;
        app.active_tab = ActiveTab::Packages;
    }

    if let Some((name, pkgs)) = action_quick_debloat {
        app.pending_modal = Some(PendingActionModal {
            title: format!(
                "{}: {name}",
                tr(lang, "Konfirmasi Quick Debloat", "Confirm Quick Debloat")
            ),
            preset_name: Some(name),
            action: DebloatAction::UninstallUser0,
            packages: pkgs,
        });
    }

    if let Some(del_id) = action_delete_custom {
        app.delete_custom_preset(&del_id);
    }

    if let Some(preset) = action_export_preset {
        match export_preset_to_dir(&preset, &presets_export_dir()) {
            Ok(path) => {
                app.log(format!("Preset exported: {}", path.display()));
                app.toast = Some((
                    format!(
                        "{}: {}",
                        tr(lang, "Preset diexport (siap dibagikan)", "Preset exported"),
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
}

#[allow(clippy::too_many_arguments)]
fn render_preset_card(
    app: &ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    preset: &Preset,
    has_device: bool,
    busy: bool,
    action_select: &mut Option<Vec<String>>,
    action_debloat: &mut Option<(String, Vec<String>)>,
    action_delete: &mut Option<String>,
    action_export: &mut Option<Preset>,
) {
    let matched_names = app.cached_preset_matches(&preset.id);
    let match_count = matched_names.len();

    let used_warnings: Vec<String> = matched_names
        .iter()
        .filter_map(|name| app.packages.iter().find(|p| &p.package_name == name))
        .filter(|p| p.launch_count >= 5)
        .map(|p| format!("{} ({}x)", p.display_label(), p.launch_count))
        .collect();

    card_frame(c).show(ui, |ui| {
        ui.set_min_height(166.0);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(&preset.name).size(15.0).strong());
                ui.label(RichText::new(&preset.subtitle).size(11.5).color(c.accent));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                if has_device {
                    let (fg, bg) = if match_count == 0 {
                        (c.green, c.green_bg)
                    } else {
                        (c.amber, c.amber_bg)
                    };
                    let lbl = if match_count == 0 {
                        tr(lang, "Bersih ✓", "Clean ✓").to_string()
                    } else {
                        format!("{match_count} {}", tr(lang, "cocok", "matched"))
                    };
                    badge(ui, &lbl, fg, bg);
                } else {
                    badge(
                        ui,
                        &format!("{} {}", preset.packages.len(), tr(lang, "aturan", "rules")),
                        c.muted,
                        c.bg_card_alt,
                    );
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if preset.is_custom {
                badge(ui, "CUSTOM", c.accent, c.blue_bg);
            }
            if preset.include_auto_detected_games {
                badge(ui, "+ Auto-Detect Game", c.amber, c.amber_bg);
            }
            for b in &preset.target_brands {
                let lbl = if b == "all" {
                    "Multi-Brand"
                } else {
                    b.as_str()
                };
                badge(ui, lbl, c.muted, c.bg_card_alt);
            }
        });

        ui.add_space(7.0);
        ui.label(
            RichText::new(&preset.description)
                .size(12.0)
                .color(c.text_secondary),
        );

        if !used_warnings.is_empty() {
            ui.add_space(5.0);
            ui.label(
                RichText::new(format!(
                    "{}: {}",
                    tr(lang, "Sering dibuka di HP ini", "Actively used on device"),
                    used_warnings.join(", ")
                ))
                .size(11.5)
                .color(c.amber),
            );
        }

        if has_device && match_count > 0 {
            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new(format!(
                    "{} {match_count} {}",
                    tr(lang, "Lihat", "Preview"),
                    tr(lang, "paket target", "target packages")
                ))
                .size(12.0)
                .color(c.text_secondary),
            )
            .id_salt(format!("preset_prev_{}", preset.id))
            .show(ui, |ui| {
                for name in &matched_names {
                    if let Some(entry) = app.packages.iter().find(|p| &p.package_name == name) {
                        subtle_card_frame(c).show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                safety_badge(ui, c, entry.effective_safety(), lang);
                                ui.label(RichText::new(entry.display_label()).strong().size(12.0));
                                ui.label(
                                    RichText::new(&entry.package_name)
                                        .monospace()
                                        .size(10.5)
                                        .color(c.muted),
                                );
                                if entry.launch_count > 0 {
                                    badge(
                                        ui,
                                        &format!("{}x", entry.launch_count),
                                        c.amber,
                                        c.amber_bg,
                                    );
                                }
                            });
                        });
                        ui.add_space(2.0);
                    }
                }
            });
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let can_run = has_device && !busy && match_count > 0;
            let btn_lbl = if app.dry_run {
                tr(lang, "Simulasi", "Simulate")
            } else {
                "Quick Debloat"
            };
            let btn_col = if app.dry_run {
                c.accent_btn
            } else {
                c.danger_btn
            };
            if primary_button(ui, c, btn_lbl, can_run, btn_col).clicked() {
                *action_debloat = Some((preset.name.clone(), matched_names.clone()));
            }
            if ui
                .add_enabled(can_run, egui::Button::new(tr(lang, "Review", "Review")))
                .clicked()
            {
                *action_select = Some(matched_names.clone());
            }
            if ui
                .button("Export JSON")
                .on_hover_text(tr(
                    lang,
                    "Export preset ini menjadi file JSON agar bisa dibagikan.",
                    "Export this preset as a shareable JSON file.",
                ))
                .clicked()
            {
                *action_export = Some(preset.clone());
            }
            if preset.is_custom && ui.button(tr(lang, "Hapus", "Delete")).clicked() {
                *action_delete = Some(preset.id.clone());
            }
        });
    });
}
