use crate::app::{ActiveTab, ColkeApp, PackageFilter, PhoneStageMode, SetupBrand, ToolsSubTab};
use crate::i18n::{Language, tr};
use crate::models::{AdbConnectionState, CheckLevel, SafetyTier, format_bytes, is_wireless_serial};
use crate::ui::{
    DeckCardSpec, ThemeColors, ToolIconKind, badge, card_frame, check_colors, compat_colors,
    deck_card, kpi_view, primary_button, section_kicker, subtle_card_frame, tool_icon,
};
use egui::{
    Color32, CornerRadius, CursorIcon, Frame, Margin, Pos2, ProgressBar, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    ScrollArea::vertical()
        .id_salt("device_check_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if let Some(info) = app.active_device_info.clone() {
                // Connected Section Header (matching studio kicker aesthetic)
                let (pill_lbl, pill_col) = match info.connection_state {
                    AdbConnectionState::Device => (tr(lang, "TERHUBUNG", "CONNECTED"), c.green),
                    AdbConnectionState::Unauthorized => {
                        (tr(lang, "OTORISASI", "AUTHORIZE"), c.amber)
                    }
                    _ => (tr(lang, "TERPUTUS", "OFFLINE"), c.red),
                };
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        section_kicker(
                            ui,
                            &c,
                            pill_lbl,
                            tr(
                                lang,
                                "Diagnostik & Kesiapan Perangkat",
                                "Device Diagnostics & Readiness",
                            ),
                            pill_col,
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(info.friendly_title())
                                    .size(21.0)
                                    .strong()
                                    .color(c.text),
                            );
                            badge(
                                ui,
                                info.form_factor.full_label(lang),
                                c.accent,
                                c.bg_card_alt,
                            );
                            let (fg, bg, _) = compat_colors(&c, info.compatibility);
                            badge(ui, info.os_flavor.label(), fg, bg);
                            if let Some((w, h)) = info.screen_size {
                                badge(ui, &format!("{w}×{h}"), c.text_secondary, c.bg_card_alt);
                            }
                        });
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = app.is_busy();
                        if primary_button(
                            ui,
                            &c,
                            if busy {
                                tr(lang, "Memindai...", "Scanning...")
                            } else {
                                info.form_factor.rescan_label(lang)
                            },
                            !busy,
                            c.accent_btn,
                        )
                        .clicked()
                        {
                            app.trigger_full_refresh();
                        }
                        if info.connection_state == AdbConnectionState::Device {
                            let in_remote = app.phone_stage_mode == PhoneStageMode::LiveRemote;
                            if ui
                                .button(if in_remote {
                                    tr(lang, "Tutup Remote", "Close Remote")
                                } else {
                                    tr(lang, "▶ Live Remote", "▶ Live Remote")
                                })
                                .on_hover_text(info.form_factor.live_remote_tooltip(lang))
                                .clicked()
                            {
                                app.phone_stage_mode = if in_remote {
                                    PhoneStageMode::DeviceInfo
                                } else {
                                    PhoneStageMode::LiveRemote
                                };
                            }
                            let has_scrcpy = app.remote.scrcpy_binary.is_some();
                            if ui
                                .button("scrcpy")
                                .on_hover_text(info.form_factor.scrcpy_tooltip(lang, has_scrcpy))
                                .clicked()
                            {
                                app.trigger_launch_scrcpy();
                            }
                        }
                    });
                });

                ui.add_space(12.0);
                kpi_view::render_victory_banner(app, ui, true);

                // Compact 1-Click Smart Clean & Boost Studio Strip (when authorized)
                if info.connection_state == AdbConnectionState::Device {
                    let rec_smart = app.recommended_smart_clean_preset();
                    let smart_sub = if let Some((ref pname, ref pkgs, bytes)) = rec_smart {
                        format!(
                            "{}: {} ({} paket • ~{}) + Trim Cache + RAM + Animasi 0.5x dalam 1 klik.",
                            tr(lang, "Preset otomatis", "Auto preset"),
                            pname,
                            pkgs.len(),
                            format_bytes(bytes)
                        )
                    } else {
                        tr(
                            lang,
                            "Perangkat sudah bersih dari bloat preset — jalankan Trim Cache + RAM + Animasi 0.5x dalam 1 klik.",
                            "Preset bloat already clean — run Trim Cache + RAM + 0.5x Animation Boost in 1 click.",
                        )
                        .to_string()
                    };
                    Frame::new()
                        .fill(c.bg_card)
                        .stroke(Stroke::new(1.1, c.green_border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(13, 10))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                tool_icon(
                                    ui,
                                    ToolIconKind::Bolt,
                                    32.0,
                                    c.green,
                                    c.green_bg,
                                    true,
                                );
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            RichText::new(tr(
                                                lang,
                                                "1-Click Smart Clean & Boost",
                                                "1-Click Smart Clean & Boost",
                                            ))
                                            .size(13.8)
                                            .strong()
                                            .color(c.text),
                                        );
                                        badge(
                                            ui,
                                            tr(lang, "NON-ROOT · AMAN", "NON-ROOT · SAFE"),
                                            c.green,
                                            c.green_bg,
                                        );
                                    });
                                    ui.label(
                                        RichText::new(smart_sub)
                                            .size(11.3)
                                            .color(c.text_secondary),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if primary_button(
                                            ui,
                                            &c,
                                            tr(
                                                lang,
                                                "Smart Clean (1-Klik)",
                                                "Smart Clean (1-Click)",
                                            ),
                                            !app.is_busy(),
                                            c.green,
                                        )
                                        .clicked()
                                        {
                                            app.smart_clean_last_report = None;
                                            app.show_smart_clean_modal = true;
                                        }
                                        if ui
                                            .button(tr(lang, "Install APK", "APK Sideload"))
                                            .on_hover_text(tr(
                                                lang,
                                                "Pasang file .apk / .apks / .xapk atau ekstrak APK dari perangkat",
                                                "Sideload .apk / .apks / .xapk files or extract APKs from device",
                                            ))
                                            .clicked()
                                        {
                                            app.tools_subtab = ToolsSubTab::ApkManager;
                                            app.active_tab = ActiveTab::Tools;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(10.0);
                }

                let active_pkg_count = app.packages.iter().filter(|p| p.is_installed_u0).count();
                let game_pkgs: Vec<_> = app
                    .packages
                    .iter()
                    .filter(|p| p.is_installed_u0 && p.is_game_detected())
                    .collect();
                let game_count = game_pkgs.len();
                let game_bytes: u64 = game_pkgs.iter().map(|p| p.apk_size_bytes).sum();

                let safe_bloat_pkgs: Vec<_> = app
                    .packages
                    .iter()
                    .filter(|p| {
                        p.is_installed_u0
                            && matches!(
                                p.effective_safety(),
                                SafetyTier::Safe | SafetyTier::Recommended
                            )
                    })
                    .collect();
                let safe_bloat_count = safe_bloat_pkgs.len();
                let safe_bloat_bytes: u64 = safe_bloat_pkgs.iter().map(|p| p.apk_size_bytes).sum();

                let pass_n = info
                    .checks
                    .iter()
                    .filter(|it| it.level == CheckLevel::Pass)
                    .count();
                let total_checks = info.checks.len().max(1);

                let (compat_fg, compat_bg, _) = compat_colors(&c, info.compatibility);
                let compat_short = match info.compatibility {
                    crate::models::CompatibilityStatus::Supported => {
                        tr(lang, "DIDUKUNG", "SUPPORTED")
                    }
                    crate::models::CompatibilityStatus::Partial => tr(lang, "SEBAGIAN", "PARTIAL"),
                    crate::models::CompatibilityStatus::Unsupported => {
                        tr(lang, "BELUM SIAP", "NOT READY")
                    }
                };

                let (disk_pill, disk_fg, disk_bg, disk_sub, disk_left, disk_prog) =
                    if let Some(st) = &info.storage {
                        let (fg, bg) = if st.use_percent >= 88 {
                            (c.red, c.red_bg)
                        } else if st.use_percent >= 72 {
                            (c.amber, c.amber_bg)
                        } else {
                            (c.blue, c.blue_bg)
                        };
                        (
                            format!("{}% DISK", st.use_percent),
                            fg,
                            bg,
                            format!(
                                "{} {} / {}",
                                tr(lang, "Sisa", "Free"),
                                st.available,
                                st.size
                            ),
                            format!("{} {}", st.used, tr(lang, "terpakai", "used")),
                            Some((st.use_percent as f32 / 100.0).clamp(0.0, 1.0)),
                        )
                    } else {
                        (
                            "—".into(),
                            c.muted,
                            c.bg_card_alt,
                            tr(lang, "Storage internal /data", "Internal storage /data").into(),
                            tr(lang, "Tidak terbaca", "Unavailable").into(),
                            None,
                        )
                    };

                // 4 Proportional Interactive Studio Deck Cards (consistent with Tools!)
                let mut jump_action: Option<(
                    ActiveTab,
                    Option<PackageFilter>,
                    Option<ToolsSubTab>,
                )> = None;

                ui.columns(4, |cols| {
                    let s1 = DeckCardSpec {
                        icon: ToolIconKind::ShieldCheck,
                        title: tr(lang, "Kesiapan Debloat", "Debloat Support"),
                        subtitle: &format!(
                            "Android {} • API {}",
                            info.android_version, info.sdk_int
                        ),
                        accent: compat_fg,
                        icon_bg: compat_bg,
                        pill_text: compat_short.into(),
                        pill_fg: compat_fg,
                        pill_bg: compat_bg,
                        metric_left: format!(
                            "{pass_n}/{total_checks} {}",
                            tr(lang, "LULUS", "PASS")
                        ),
                        metric_right: if info.can_restore_existing {
                            tr(lang, "Pulihkan 1-Klik", "1-Click Restore").into()
                        } else {
                            "Non-Root".into()
                        },
                        progress: Some(pass_n as f32 / total_checks as f32),
                        selected: true,
                        clickable: false,
                    };
                    deck_card(&mut cols[0], &c, "dev_deck_compat", &s1);

                    let game_accent = if game_count > 0 { c.amber } else { c.green };
                    let game_bg = if game_count > 0 {
                        c.amber_bg
                    } else {
                        c.green_bg
                    };
                    let s2 = DeckCardSpec {
                        icon: ToolIconKind::Gamepad,
                        title: tr(lang, "Game & Auto-Install", "Games & Auto"),
                        subtitle: if game_count > 0 {
                            tr(lang, "Klik untuk review & hapus", "Click to review & clean")
                        } else {
                            tr(lang, "Bebas game bloatware", "No game bloatware found")
                        },
                        accent: game_accent,
                        icon_bg: game_bg,
                        pill_text: format!("{game_count} GAME"),
                        pill_fg: game_accent,
                        pill_bg: game_bg,
                        metric_left: if game_bytes > 0 {
                            format!("~{}", format_bytes(game_bytes))
                        } else {
                            tr(lang, "Bersih", "Clean").into()
                        },
                        metric_right: tr(lang, "Lihat →", "Inspect →").into(),
                        progress: Some(if active_pkg_count > 0 {
                            ((game_count as f32 / 12.0).min(1.0)).max(if game_count > 0 {
                                0.12
                            } else {
                                0.0
                            })
                        } else {
                            0.0
                        }),
                        selected: false,
                        clickable: true,
                    };
                    if deck_card(&mut cols[1], &c, "dev_deck_games", &s2) {
                        jump_action =
                            Some((ActiveTab::Packages, Some(PackageFilter::GamesAndAuto), None));
                    }

                    let s3 = DeckCardSpec {
                        icon: ToolIconKind::Bolt,
                        title: tr(lang, "Bloat Aman", "Safe Bloat"),
                        subtitle: &format!(
                            "{} {active_pkg_count} {}",
                            tr(lang, "Dari", "Out of"),
                            tr(lang, "paket aktif", "active pkgs")
                        ),
                        accent: c.accent,
                        icon_bg: c.blue_bg,
                        pill_text: format!("{safe_bloat_count} AMAN"),
                        pill_fg: c.accent,
                        pill_bg: c.blue_bg,
                        metric_left: if safe_bloat_bytes > 0 {
                            format!("~{}", format_bytes(safe_bloat_bytes))
                        } else {
                            format!("{safe_bloat_count} paket")
                        },
                        metric_right: tr(lang, "Buka Paket →", "Open →").into(),
                        progress: Some(if active_pkg_count > 0 {
                            (safe_bloat_count as f32 / active_pkg_count as f32 * 4.0)
                                .clamp(0.0, 1.0)
                        } else {
                            0.0
                        }),
                        selected: false,
                        clickable: true,
                    };
                    if deck_card(&mut cols[2], &c, "dev_deck_bloat", &s3) {
                        jump_action =
                            Some((ActiveTab::Packages, Some(PackageFilter::SafeBloat), None));
                    }

                    let s4 = DeckCardSpec {
                        icon: ToolIconKind::HardDrive,
                        title: tr(lang, "Storage Internal", "Internal Storage"),
                        subtitle: &disk_sub,
                        accent: disk_fg,
                        icon_bg: disk_bg,
                        pill_text: disk_pill,
                        pill_fg: disk_fg,
                        pill_bg: disk_bg,
                        metric_left: disk_left,
                        metric_right: tr(lang, "Bersihkan →", "Clean →").into(),
                        progress: disk_prog,
                        selected: false,
                        clickable: true,
                    };
                    if deck_card(&mut cols[3], &c, "dev_deck_storage", &s4) {
                        jump_action = Some((ActiveTab::Tools, None, Some(ToolsSubTab::Cache)));
                    }
                });

                if let Some((tab, pkg_f, tool_sub)) = jump_action {
                    if let Some(f) = pkg_f {
                        app.package_filter = f;
                    }
                    if let Some(sub) = tool_sub {
                        app.tools_subtab = sub;
                    }
                    app.active_tab = tab;
                }

                ui.add_space(12.0);

                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        card_frame(&c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                tool_icon(
                                    ui,
                                    ToolIconKind::Smartphone,
                                    36.0,
                                    c.accent,
                                    c.blue_bg,
                                    true,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "Profil Perangkat & ROM",
                                            "Device & ROM Profile",
                                        ))
                                        .size(14.5)
                                        .strong(),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} ({})",
                                            info.friendly_title(),
                                            info.device_codename
                                        ))
                                        .size(11.5)
                                        .color(c.muted),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        badge(
                                            ui,
                                            if is_wireless_serial(&info.serial) {
                                                "WI-FI ADB"
                                            } else {
                                                "USB ADB"
                                            },
                                            c.green,
                                            c.green_bg,
                                        );
                                    },
                                );
                            });
                            ui.add_space(10.0);
                            egui::Grid::new("dev_spec_grid_v2")
                                .num_columns(2)
                                .spacing([16.0, 7.0])
                                .show(ui, |ui| {
                                    spec_row(
                                        ui,
                                        &c,
                                        tr(lang, "Perangkat", "Device"),
                                        &info.friendly_title(),
                                    );
                                    spec_row(
                                        ui,
                                        &c,
                                        "Codename / ROM",
                                        &format!(
                                            "{} ({})",
                                            info.device_codename, info.product_name
                                        ),
                                    );
                                    spec_row(ui, &c, "Build OS", &info.os_display);
                                    spec_row(ui, &c, "Serial ADB", &info.serial);
                                    spec_row(
                                        ui,
                                        &c,
                                        "1-Click Restore",
                                        if info.can_restore_existing {
                                            tr(
                                                lang,
                                                "Didukung penuh (install-existing)",
                                                "Fully supported (install-existing)",
                                            )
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
                                        RichText::new(tr(
                                            lang,
                                            "Kapasitas Penyimpanan",
                                            "Internal Storage",
                                        ))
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
                                        .desired_height(8.0)
                                        .corner_radius(CornerRadius::same(4))
                                        .fill(disk_fg),
                                );
                            }

                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Profil User Android",
                                    "Android User Profiles",
                                ))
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
                                if ui
                                    .button(tr(lang, "Buka Tools →", "Open Tools →"))
                                    .clicked()
                                {
                                    app.active_tab = ActiveTab::Tools;
                                }
                            });
                        });

                        ui.add_space(10.0);
                        render_tools_and_settings_card(app, ui, &c, lang);
                    });

                    cols[1].vertical(|ui| {
                        card_frame(&c).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                tool_icon(
                                    ui,
                                    ToolIconKind::ShieldCheck,
                                    36.0,
                                    compat_fg,
                                    compat_bg,
                                    true,
                                );
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "Checklist Kompatibilitas Debloat",
                                            "Debloat Compatibility Checklist",
                                        ))
                                        .size(14.5)
                                        .strong(),
                                    );
                                    ui.label(
                                        RichText::new(tr(
                                            lang,
                                            "Verifikasi aman non-root & proteksi anti-bootloop ROM",
                                            "Non-root safety verification & ROM bootloop guard",
                                        ))
                                        .size(11.5)
                                        .color(c.muted),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        badge(
                                            ui,
                                            &format!(
                                                "{pass_n}/{total_checks} {}",
                                                tr(lang, "LULUS", "PASS")
                                            ),
                                            c.green,
                                            c.green_bg,
                                        );
                                    },
                                );
                            });
                            ui.add_space(10.0);

                            for item in &info.checks {
                                let (lbl, fg, bg) = check_colors(&c, item.level, lang);
                                let row = subtle_card_frame(&c).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add_space(4.0);
                                        badge(ui, lbl, fg, bg);
                                        ui.label(RichText::new(&item.title).strong().size(13.0));
                                    });
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(&item.detail)
                                                .size(12.0)
                                                .color(c.text_secondary),
                                        );
                                    });
                                    if let Some(hint) = &item.fix_hint {
                                        ui.add_space(3.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}: {hint}",
                                                    tr(lang, "Saran", "Tip")
                                                ))
                                                .size(11.5)
                                                .color(c.amber),
                                            );
                                        });
                                    }
                                });
                                // Sleek left status accent bar on each check card
                                let r = row.response.rect;
                                let bar = egui::Rect::from_min_max(
                                    Pos2::new(r.left() + 1.0, r.top() + 8.0),
                                    Pos2::new(r.left() + 4.0, r.bottom() - 8.0),
                                );
                                ui.painter().rect_filled(bar, CornerRadius::same(2), fg);
                                ui.add_space(6.0);
                            }
                        });
                    });
                });
            } else {
                // Disconnected (Standby) — Reference-faithful Brand Identification & USB Setup Studio
                section_kicker(
                    ui,
                    &c,
                    tr(lang, "DETEKSI OTOMATIS", "AUTO DETECT"),
                    tr(
                        lang,
                        "Deteksi USB Otomatis & Panduan Setup Perangkat",
                        "Automatic USB Detection & Device Setup",
                    ),
                    c.accent_btn,
                );
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(12.0);

                // Even in Standby, show returning user's cumulative "Anda Menang Banyak!!" Victory Banner!
                kpi_view::render_victory_banner(app, ui, false);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Identifikasi perangkat Anda",
                            "Identify your device",
                        ))
                        .size(22.0)
                        .strong()
                        .color(c.text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = app.is_busy();
                        if primary_button(
                            ui,
                            &c,
                            if busy {
                                tr(lang, "Memindai...", "Scanning...")
                            } else {
                                tr(lang, "Pindai USB", "Scan USB")
                            },
                            !busy,
                            c.accent_btn,
                        )
                        .clicked()
                        {
                            app.trigger_full_refresh();
                        }
                        if ui.button("Wi-Fi ADB").clicked() {
                            app.show_wireless_modal = true;
                        }
                        if ui
                            .button(tr(
                                lang,
                                "Perangkat Didukung",
                                "Supported Devices",
                            ))
                            .on_hover_text(tr(
                                lang,
                                "Lihat daftar HP, Tablet, STB & Car Head Unit yang teruji Debloat, Tools & Flash",
                                "Browse verified Phones, Tablets, STBs & Car Head Units (Debloat, Tools & Flash)",
                            ))
                            .clicked()
                        {
                            app.active_tab = ActiveTab::SupportedDevices;
                        }
                        if app.adb_version_text.starts_with("Error:")
                            && primary_button(
                                ui,
                                &c,
                                tr(lang, "Unduh ADB", "Download ADB"),
                                !busy,
                                c.amber,
                            )
                            .clicked()
                        {
                            app.trigger_download_adb();
                        }
                    });
                });

                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(lang, "Merek / Jenis Perangkat", "Brand / Device Type"))
                        .size(12.0)
                        .strong()
                        .color(c.text_secondary),
                );
                ui.add_space(4.0);

                // Reference-style Brand Dropdown Bar
                let combo_w = ui.available_width().min(680.0);
                egui::ComboBox::from_id_salt("setup_brand_dropdown")
                    .width(combo_w)
                    .selected_text(format!(
                        "{}   {}",
                        app.setup_brand.card_mark(),
                        app.setup_brand.display_name()
                    ))
                    .show_ui(ui, |ui| {
                        for &brand in SetupBrand::ALL {
                            if ui
                                .selectable_value(
                                    &mut app.setup_brand,
                                    brand,
                                    format!("{} — {}", brand.card_mark(), brand.display_name()),
                                )
                                .clicked()
                            {
                                app.usb_guide_brand = brand.to_usb_guide_brand();
                            }
                        }
                    });

                ui.add_space(8.0);

                // Reference-style Popular + Other Brands 4-Column Card Picker
                Frame::new()
                    .fill(c.bg_card)
                    .stroke(Stroke::new(1.0, c.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_max_width(combo_w);
                        ui.label(
                            RichText::new(tr(lang, "MEREK POPULER", "POPULAR BRANDS"))
                                .size(10.5)
                                .strong()
                                .color(c.muted),
                        );
                        ui.add_space(6.0);

                        for row in SetupBrand::POPULAR.chunks(4) {
                            ui.columns(4, |cols| {
                                for (idx, &brand) in row.iter().enumerate() {
                                    if brand_tile(
                                        &mut cols[idx],
                                        &c,
                                        brand,
                                        app.setup_brand == brand,
                                    ) {
                                        app.setup_brand = brand;
                                        app.usb_guide_brand = brand.to_usb_guide_brand();
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "MEREK & JENIS PERANGKAT LAINNYA",
                                "OTHER BRANDS & DEVICE TYPES",
                            ))
                            .size(10.5)
                            .strong()
                            .color(c.muted),
                        );
                        ui.add_space(6.0);

                        for row in SetupBrand::OTHER.chunks(4) {
                            ui.columns(4, |cols| {
                                for (idx, &brand) in row.iter().enumerate() {
                                    if brand_tile(
                                        &mut cols[idx],
                                        &c,
                                        brand,
                                        app.setup_brand == brand,
                                    ) {
                                        app.setup_brand = brand;
                                        app.usb_guide_brand = brand.to_usb_guide_brand();
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }
                    });

                ui.add_space(12.0);

                // Tailored 3-Step USB Setup Guide for the Selected Brand
                let (s1, s2, s3) = app.setup_brand.usb_guide_steps(lang);
                card_frame(&c).show(ui, |ui| {
                    ui.set_max_width(combo_w);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} — {}",
                                tr(lang, "Langkah Koneksi USB", "USB Connection Steps"),
                                app.setup_brand.display_name()
                            ))
                            .size(14.0)
                            .strong()
                            .color(c.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(tr(lang, "Panduan Lengkap", "Full Guide"))
                                .clicked()
                            {
                                app.usb_guide_brand = app.setup_brand.to_usb_guide_brand();
                                app.help_guide_track = crate::app::HelpGuideTrack::from_form_factor(
                                    app.setup_brand.form_factor(),
                                );
                                app.active_tab = ActiveTab::Help;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    for (num, text) in [("1", s1), ("2", s2), ("3", s3)] {
                        ui.horizontal(|ui| {
                            Frame::new()
                                .fill(c.bg_card_alt)
                                .stroke(Stroke::new(1.0, c.border_strong))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(num)
                                            .monospace()
                                            .size(11.0)
                                            .strong()
                                            .color(c.accent),
                                    );
                                });
                            ui.label(RichText::new(text).size(12.5).color(c.text_secondary));
                        });
                        ui.add_space(4.0);
                    }
                });

                ui.add_space(10.0);
                render_tools_and_settings_card(app, ui, &c, lang);
            }
        });
}

fn brand_tile(ui: &mut Ui, c: &ThemeColors, brand: SetupBrand, selected: bool) -> bool {
    let w = ui.available_width();
    let h = 54.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let active_fill = if c.dark {
        Color32::from_rgb(31, 88, 66)
    } else {
        Color32::from_rgb(30, 67, 53)
    };
    let fill = if selected {
        active_fill
    } else if resp.hovered() {
        c.bg_hover
    } else {
        c.bg_card_alt
    };
    let stroke = if selected {
        Stroke::new(1.4, active_fill)
    } else if resp.hovered() {
        Stroke::new(1.2, c.accent)
    } else {
        Stroke::new(1.0, c.border)
    };

    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), fill);
    p.rect_stroke(rect, CornerRadius::same(7), stroke, StrokeKind::Inside);

    let mark_col = if selected {
        Color32::from_rgb(245, 252, 248)
    } else {
        c.text
    };
    let sub_col = if selected {
        Color32::from_rgb(196, 224, 212)
    } else {
        c.muted
    };

    p.text(
        Pos2::new(rect.center().x, rect.top() + 20.0),
        egui::Align2::CENTER_CENTER,
        brand.card_mark(),
        egui::FontId::proportional(13.5),
        mark_col,
    );
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 13.0),
        egui::Align2::CENTER_CENTER,
        brand.display_name(),
        egui::FontId::proportional(10.0),
        sub_col,
    );

    resp.clicked()
}

fn render_tools_and_settings_card(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
) {
    let busy = app.is_busy();
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            tool_icon(ui, ToolIconKind::BackupZip, 34.0, c.blue, c.blue_bg, false);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Pengaturan, ADB & Database Komunitas (UAD-ng)",
                        "Settings, ADB & Community Database (UAD-ng)",
                    ))
                    .size(14.0)
                    .strong(),
                );
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Hotplug watcher, auto-backup .apk, binary ADB, dan sinkronisasi database UAD-ng.",
                        "Hotplug watcher, .apk auto-backup, ADB path, and UAD-ng community database sync.",
                    ))
                    .size(11.0)
                    .color(c.muted),
                );
            });
        });
        ui.add_space(10.0);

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
            prefs_changed |= ui
                .checkbox(
                    &mut app.settings.auto_check_updates,
                    tr(lang, "Cek Update GitHub Otomatis", "Auto-Check GitHub Updates"),
                )
                .on_hover_text(tr(
                    lang,
                    "Mengecek rilis terbaru ColkeApp di GitHub secara diam-diam saat start & tiap 6 jam.",
                    "Silently checks GitHub Releases on launch & every 6 hours and notifies you when a newer version is available.",
                ))
                .changed();
        });
        if prefs_changed {
            app.persist_settings();
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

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
