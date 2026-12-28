use crate::app::{ActiveTab, ColkeApp};
use crate::i18n::{Language, tr};
use crate::models::SafetyTier;
use crate::ui::{
    ThemeColors, badge, card_frame, check_colors, compat_colors, kpi_card, primary_button,
    subtle_card_frame,
};
use egui::{ProgressBar, RichText, ScrollArea, Ui};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ScrollArea::vertical()
        .id_salt("device_check_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Section header
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Diagnostik & Kesiapan Perangkat",
                            "Device Diagnostics & Debloat Readiness",
                        ))
                        .size(19.0)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Memeriksa koneksi USB/Wi-Fi, otorisasi ADB, kompatibilitas ROM, dan proteksi sistem.",
                            "Verifies USB/Wi-Fi connection, ADB authorization, ROM compatibility, and bootloop safeguards.",
                        ))
                        .size(12.0)
                        .color(c.muted),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let busy = app.is_busy();
                    if primary_button(
                        ui,
                        &c,
                        if busy {
                            tr(lang, "Memindai...", "Scanning...")
                        } else {
                            tr(lang, "Scan Ulang HP", "Rescan Device")
                        },
                        !busy,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        app.trigger_full_refresh();
                    }
                    if ui
                        .button(tr(lang, "Wi-Fi ADB", "Wi-Fi ADB"))
                        .clicked()
                    {
                        app.show_wireless_modal = true;
                    }
                });
            });

            ui.add_space(12.0);

            if let Some(info) = app.active_device_info.clone() {
                let active_pkg_count = app.packages.iter().filter(|p| p.is_installed_u0).count();
                let game_count = app
                    .packages
                    .iter()
                    .filter(|p| p.is_installed_u0 && p.is_game_detected())
                    .count();
                let safe_bloat_count = app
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

                let (compat_fg, _, _) = compat_colors(&c, info.compatibility);
                let compat_short = match info.compatibility {
                    crate::models::CompatibilityStatus::Supported => "SUPPORTED",
                    crate::models::CompatibilityStatus::Partial => "PARTIAL",
                    crate::models::CompatibilityStatus::Unsupported => "NOT READY",
                };

                let (storage_val, storage_sub, storage_col) = if let Some(st) = &info.storage {
                    let col = if st.use_percent >= 88 {
                        c.red
                    } else if st.use_percent >= 72 {
                        c.amber
                    } else {
                        c.accent
                    };
                    (
                        format!("{} / {}", st.used, st.size),
                        format!(
                            "{} {} ({}%)",
                            tr(lang, "Sisa", "Free"),
                            st.available,
                            st.use_percent
                        ),
                        col,
                    )
                } else {
                    ("—".into(), tr(lang, "Tidak terbaca", "Unavailable").into(), c.muted)
                };

                ui.columns(4, |cols| {
                    kpi_card(
                        &mut cols[0],
                        &c,
                        tr(lang, "SUPPORT DEBLOAT", "DEBLOAT SUPPORT"),
                        compat_short,
                        &format!("Android {} • API {}", info.android_version, info.sdk_int),
                        compat_fg,
                    );
                    kpi_card(
                        &mut cols[1],
                        &c,
                        tr(lang, "GAME & AUTO-INSTALL", "GAMES & AUTO-INSTALL"),
                        &format!("{game_count} {}", tr(lang, "terdeteksi", "detected")),
                        if game_count > 0 {
                            tr(lang, "Siap dibersihkan via preset", "Ready to clean via preset")
                        } else {
                            tr(lang, "Tidak ada game bloat", "No game bloat found")
                        },
                        if game_count > 0 { c.amber } else { c.green },
                    );
                    kpi_card(
                        &mut cols[2],
                        &c,
                        tr(lang, "KANDIDAT BLOAT AMAN", "SAFE BLOAT CANDIDATES"),
                        &format!("{safe_bloat_count} {}", tr(lang, "paket", "pkgs")),
                        &format!(
                            "{} {active_pkg_count} {}",
                            tr(lang, "Dari", "Out of"),
                            tr(lang, "paket aktif", "active pkgs")
                        ),
                        c.accent,
                    );
                    kpi_card(
                        &mut cols[3],
                        &c,
                        tr(lang, "PENYIMPANAN (/data)", "STORAGE (/data)"),
                        &storage_val,
                        &storage_sub,
                        storage_col,
                    );
                });

                ui.add_space(12.0);

                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        card_frame(&c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Profil Perangkat & ROM",
                                        "Device & ROM Profile",
                                    ))
                                    .size(14.5)
                                    .strong(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        badge(ui, info.os_flavor.label(), c.blue, c.blue_bg);
                                    },
                                );
                            });
                            ui.add_space(8.0);
                            egui::Grid::new("dev_spec_grid_v1")
                                .num_columns(2)
                                .spacing([16.0, 6.0])
                                .show(ui, |ui| {
                                    spec_row(ui, &c, tr(lang, "Perangkat", "Device"), &info.friendly_title());
                                    spec_row(
                                        ui,
                                        &c,
                                        "Codename / ROM",
                                        &format!("{} ({})", info.device_codename, info.product_name),
                                    );
                                    spec_row(ui, &c, "Build OS", &info.os_display);
                                    spec_row(ui, &c, "Serial ADB", &info.serial);
                                    spec_row(
                                        ui,
                                        &c,
                                        "1-Click Restore",
                                        if info.can_restore_existing {
                                            tr(lang, "Didukung penuh (install-existing)", "Fully supported (install-existing)")
                                        } else {
                                            tr(lang, "Terbatas (API < 28)", "Limited (API < 28)")
                                        },
                                    );
                                    spec_row(ui, &c, "Verified Boot", &info.bootloader_state);
                                });

                            if let Some(st) = &info.storage {
                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(tr(lang, "Kapasitas Penyimpanan", "Internal Storage"))
                                            .size(12.0)
                                            .strong()
                                            .color(c.muted),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} / {} ({} {})",
                                                    st.used,
                                                    st.size,
                                                    st.available,
                                                    tr(lang, "tersedia", "free")
                                                ))
                                                .size(11.5)
                                                .color(c.text_secondary),
                                            );
                                        },
                                    );
                                });
                                ui.add_space(4.0);
                                let frac = (st.use_percent as f32 / 100.0).clamp(0.0, 1.0);
                                ui.add(
                                    ProgressBar::new(frac)
                                        .desired_height(10.0)
                                        .corner_radius(egui::CornerRadius::same(5)),
                                );
                            }

                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(tr(lang, "Profil User Android", "Android User Profiles"))
                                    .size(12.0)
                                    .strong()
                                    .color(c.muted),
                            );
                            ui.add_space(5.0);
                            ui.horizontal_wrapped(|ui| {
                                for u in &info.users {
                                    let lbl = format!(
                                        "User {} • {}{}",
                                        u.id,
                                        u.name,
                                        if u.running { " (running)" } else { "" }
                                    );
                                    badge(ui, &lbl, c.blue, c.blue_bg);
                                }
                                if info.users.is_empty() {
                                    badge(ui, "User 0 • Default", c.blue, c.blue_bg);
                                }
                            });

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if primary_button(
                                    ui,
                                    &c,
                                    tr(lang, "Buka Quick Presets →", "Open Quick Presets →"),
                                    true,
                                    c.accent_btn,
                                )
                                .clicked()
                                {
                                    app.active_tab = ActiveTab::Presets;
                                }
                                if ui
                                    .button(tr(lang, "Jelajahi Paket →", "Browse Packages →"))
                                    .clicked()
                                {
                                    app.active_tab = ActiveTab::Packages;
                                }
                            });
                        });

                        ui.add_space(10.0);
                        render_tools_and_settings_card(app, ui, &c, lang);
                    });

                    cols[1].vertical(|ui| {
                        card_frame(&c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Checklist Kompatibilitas Debloat",
                                        "Debloat Compatibility Checklist",
                                    ))
                                    .size(14.5)
                                    .strong(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let pass_n = info
                                            .checks
                                            .iter()
                                            .filter(|it| {
                                                it.level == crate::models::CheckLevel::Pass
                                            })
                                            .count();
                                        badge(
                                            ui,
                                            &format!("{pass_n} PASS"),
                                            c.green,
                                            c.green_bg,
                                        );
                                    },
                                );
                            });
                            ui.add_space(8.0);

                            for item in &info.checks {
                                subtle_card_frame(&c).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let (lbl, fg, bg) = check_colors(&c, item.level);
                                        badge(ui, lbl, fg, bg);
                                        ui.label(RichText::new(&item.title).strong().size(13.0));
                                    });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(&item.detail)
                                            .size(12.0)
                                            .color(c.text_secondary),
                                    );
                                    if let Some(hint) = &item.fix_hint {
                                        ui.add_space(3.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "{}: {hint}",
                                                tr(lang, "Saran", "Tip")
                                            ))
                                            .size(11.5)
                                            .color(c.amber),
                                        );
                                    }
                                });
                                ui.add_space(6.0);
                            }
                        });
                    });
                });
            } else {
                card_frame(&c).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Panduan Koneksi HP Android ke ColkeApp",
                            "How to Connect Your Android Phone to ColkeApp",
                        ))
                        .size(16.0)
                        .strong(),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Ikuti langkah berikut sampai Quick Debloat Wizard di atas otomatis berubah hijau:",
                            "Follow these steps until the Quick Debloat Wizard above automatically turns green:",
                        ))
                        .color(c.text_secondary),
                    );
                    ui.add_space(10.0);

                    ui.columns(2, |cols| {
                        onboarding_step(
                            &mut cols[0],
                            &c,
                            tr(lang, "1. Aktifkan Opsi Pengembang", "1. Enable Developer Options"),
                            tr(
                                lang,
                                "Pengaturan -> Tentang Ponsel -> ketuk Build Number / Versi OS 7x.",
                                "Settings -> About Phone -> tap Build Number / OS Version 7 times.",
                            ),
                        );
                        cols[0].add_space(8.0);
                        onboarding_step(
                            &mut cols[0],
                            &c,
                            tr(lang, "2. Nyalakan USB Debugging", "2. Turn On USB Debugging"),
                            tr(
                                lang,
                                "Opsi Pengembang -> aktifkan USB Debugging (Xiaomi: aktifkan juga Security Settings).",
                                "Developer Options -> enable USB Debugging (Xiaomi: also enable Security Settings).",
                            ),
                        );

                        onboarding_step(
                            &mut cols[1],
                            &c,
                            tr(lang, "3. Colok USB atau Pakai Wi-Fi ADB", "3. Plug USB or Use Wi-Fi ADB"),
                            tr(
                                lang,
                                "Gunakan kabel data USB (Transfer File / MTP) atau klik tombol 'Wi-Fi ADB' di atas.",
                                "Use a USB data cable (File Transfer / MTP) or click the 'Wi-Fi ADB' button above.",
                            ),
                        );
                        cols[1].add_space(8.0);
                        onboarding_step(
                            &mut cols[1],
                            &c,
                            tr(lang, "4. Setujui Pop-up RSA di HP", "4. Approve RSA Prompt on Phone"),
                            tr(
                                lang,
                                "Centang 'Always allow' lalu tekan Allow. ColkeApp mendeteksi otomatis.",
                                "Check 'Always allow' and tap Allow. ColkeApp auto-detects immediately.",
                            ),
                        );
                    });
                });

                ui.add_space(10.0);
                render_tools_and_settings_card(app, ui, &c, lang);
            }
        });
}

fn onboarding_step(ui: &mut Ui, c: &ThemeColors, title: &str, body: &str) {
    subtle_card_frame(c).show(ui, |ui| {
        ui.set_min_height(64.0);
        ui.label(RichText::new(title).strong().color(c.accent));
        ui.add_space(3.0);
        ui.label(RichText::new(body).size(12.0).color(c.text_secondary));
    });
}

fn render_tools_and_settings_card(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
) {
    let busy = app.is_busy();
    card_frame(c).show(ui, |ui| {
        ui.label(
            RichText::new(tr(
                lang,
                "Pengaturan, ADB & Database Komunitas (UAD-ng)",
                "Settings, ADB & Community Database (UAD-ng)",
            ))
            .size(14.0)
            .strong(),
        );
        ui.add_space(8.0);

        // Quick preference checkboxes
        let mut prefs_changed = false;
        ui.horizontal_wrapped(|ui| {
            prefs_changed |= ui
                .checkbox(
                    &mut app.settings.auto_watch_usb,
                    tr(lang, "Auto-Detect USB Hotplug", "Auto-Detect USB Hotplug"),
                )
                .changed();
            prefs_changed |= ui
                .checkbox(
                    &mut app.settings.auto_backup_apk,
                    tr(
                        lang,
                        "Auto-Backup .apk (3rd-Party)",
                        "Auto-Backup .apk (3rd-Party)",
                    ),
                )
                .on_hover_text(tr(
                    lang,
                    "Menarik file .apk dari HP sebelum uninstall aplikasi non-sistem agar bisa di-restore 1-klik.",
                    "Pulls .apk backup before uninstalling 3rd-party apps so they can be 1-click restored.",
                ))
                .changed();
            prefs_changed |= ui
                .checkbox(
                    &mut app.settings.include_usage_stats,
                    tr(lang, "Baca Usage Stats", "Read Usage Stats"),
                )
                .changed();
        });
        if prefs_changed {
            app.persist_settings();
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        // UAD-ng Community Database Sync row
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("UAD-ng Community DB:")
                    .strong()
                    .size(12.0)
                    .color(c.text_secondary),
            );
            let uad_n = app.uad_db.len();
            if uad_n > 0 {
                badge(
                    ui,
                    &format!("{uad_n} {}", tr(lang, "paket tersinkron", "packages synced")),
                    c.green,
                    c.green_bg,
                );
            } else {
                badge(
                    ui,
                    tr(lang, "Belum disinkron (opsional)", "Not synced yet (optional)"),
                    c.muted,
                    c.bg_card_alt,
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new(tr(
                            lang,
                            "Sync Database UAD-ng",
                            "Sync UAD-ng Database",
                        )),
                    )
                    .on_hover_text(tr(
                        lang,
                        "Unduh 1.500+ definisi paket Android komunitas (tetap menjaga kunci bootloop ColkeApp).",
                        "Download 1,500+ community package definitions (ColkeApp bootloop locks always take priority).",
                    ))
                    .clicked()
                {
                    app.trigger_sync_uad();
                }
            });
        });

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        // ADB Binary path & auto-download
        ui.horizontal(|ui| {
            ui.label(RichText::new("ADB:").strong().size(12.0).color(c.muted));
            ui.add(
                egui::TextEdit::singleline(&mut app.adb_path_input)
                    .desired_width((ui.available_width() - 255.0).max(160.0))
                    .hint_text("/path/to/platform-tools/adb"),
            );
            if ui.button(tr(lang, "Terapkan", "Apply")).clicked() {
                app.apply_adb_path();
            }
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(tr(lang, "Download ADB", "Download ADB")),
                )
                .on_hover_text(tr(
                    lang,
                    "Unduh Google Android Platform-Tools resmi otomatis untuk OS ini.",
                    "Auto-download official Google Android Platform-Tools for this OS.",
                ))
                .clicked()
            {
                app.trigger_download_adb();
            }
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("Status: {}", app.adb_version_text))
                .size(11.0)
                .color(c.muted),
        );
    });
}

fn spec_row(ui: &mut Ui, c: &ThemeColors, key: &str, val: &str) {
    ui.label(RichText::new(key).size(12.0).color(c.muted));
    ui.label(RichText::new(val).size(12.5).strong());
    ui.end_row();
}
