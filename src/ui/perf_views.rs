//! Studio UI views for the 4 new Android Performance & Maintenance Tools:
//! - Quick Boost & Tune (Animation Scale 0.5x + System Private DNS + ART App Booster)
//! - App Hibernate / Background Restrictor (`appops` + `standby-bucket`, reversible 1-click)
//! - Thermal, Battery & Live CPU Health Monitor (with inline Force Stop / Hibernate)
//! - Deep Junk & Leftover APK Cleaner (`.apk`, messenger Sent/Cache, orphan `/sdcard/Android/data`)

use crate::app::{ColkeApp, HibernateFilter};
use crate::i18n::{Language, tr};
use crate::models::{JunkItemKind, format_bytes, format_epoch_date};
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, kpi_card, primary_button, status_dot,
    subtle_card_frame, tool_icon,
};
use egui::{CornerRadius, Frame, Margin, ProgressBar, RichText, ScrollArea, Stroke, Ui};
use egui_extras::{Column, TableBuilder};

// ============================================================================
// 1. Quick Boost & Tune (Animation Scale + Private DNS + ART App Booster)
// ============================================================================

pub fn render_boost_and_tune(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    ScrollArea::vertical()
        .id_salt("tools_boost_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Top summary row
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Quick Tune-Up & ART App Booster",
                        "Quick Tune-Up & ART App Booster",
                    ))
                    .size(16.0)
                    .strong(),
                );
                if let Some(st) = &app.tune_state {
                    badge(
                        ui,
                        &format!("ANIM {:.2}x", st.window_scale),
                        if st.window_scale <= 0.55 {
                            c.green
                        } else {
                            c.accent
                        },
                        if st.window_scale <= 0.55 {
                            c.green_bg
                        } else {
                            c.blue_bg
                        },
                    );
                    let dns_lbl = if st.private_dns_mode == "hostname"
                        && !st.private_dns_specifier.is_empty()
                    {
                        format!("DNS: {}", st.private_dns_specifier)
                    } else {
                        format!("DNS: {}", st.private_dns_mode)
                    };
                    badge(
                        ui,
                        &dns_lbl,
                        if st.private_dns_mode == "hostname" {
                            c.green
                        } else {
                            c.muted
                        },
                        if st.private_dns_mode == "hostname" {
                            c.green_bg
                        } else {
                            c.bg_card_alt
                        },
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(tr(lang, "Baca Ulang Status", "Refresh Status")),
                        )
                        .clicked()
                    {
                        app.trigger_scan_tune_state();
                    }
                });
            });

            ui.add_space(10.0);

            // Row 1: Animation Speed Tuner + Private DNS side-by-side
            ui.columns(2, |cols| {
                // Card A: Animation Scale Speed Tuner
                card_frame(c).show(&mut cols[0], |ui| {
                    ui.set_min_height(198.0);
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::Bolt, 36.0, c.green, c.green_bg, true);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "UI Speed & Animation Tuner",
                                    "UI Speed & Animation Tuner",
                                ))
                                .size(14.0)
                                .strong(),
                            );
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Skala 0.5x membuat buka-tutup aplikasi & transisi layar 2x lebih gesit tanpa mengorbankan kestabilan.",
                                    "0.5x scale makes app transitions & navigation feel 2x snappier with zero stability risk.",
                                ))
                                .size(11.5)
                                .color(c.text_secondary),
                            );
                        });
                    });
                    ui.add_space(10.0);

                    let cur_scale = app.tune_state.as_ref().map(|s| s.window_scale).unwrap_or(1.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Skala aktif saat ini:", "Current active scale:"))
                                .size(11.5)
                                .color(c.muted),
                        );
                        if let Some(st) = &app.tune_state {
                            ui.label(
                                RichText::new(format!(
                                    "Window {:.2}x · Trans {:.2}x · Anim {:.2}x",
                                    st.window_scale, st.transition_scale, st.animator_scale
                                ))
                                .monospace()
                                .size(11.0)
                                .strong()
                                .color(c.accent),
                            );
                        } else {
                            ui.label(RichText::new("—").color(c.muted));
                        }
                    });
                    ui.add_space(10.0);

                    ui.horizontal_wrapped(|ui| {
                        let presets = [
                            (
                                0.5_f32,
                                tr(lang, "0.5x Prima (Rekomendasi)", "0.5x Snappy (Recommended)"),
                                true,
                            ),
                            (0.75_f32, tr(lang, "0.75x Halus", "0.75x Smooth"), false),
                            (0.0_f32, tr(lang, "0.0x Instan", "0.0x Instant"), false),
                            (1.0_f32, tr(lang, "1.0x Standar", "1.0x Default"), false),
                        ];
                        for (val, lbl, is_rec) in presets {
                            let active = (cur_scale - val).abs() < 0.05;
                            let fill = if active || is_rec {
                                c.accent_btn
                            } else {
                                c.bg_card_alt
                            };
                            let resp = if active || is_rec {
                                primary_button(ui, c, lbl, !busy, fill)
                            } else {
                                ui.add_enabled(!busy, egui::Button::new(lbl))
                            };
                            if resp.clicked() {
                                app.trigger_apply_animation_scale(val);
                            }
                        }
                    });
                });

                // Card B: System Private DNS Ad-Blocker
                card_frame(c).show(&mut cols[1], |ui| {
                    ui.set_min_height(198.0);
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::ShieldCheck, 36.0, c.accent, c.blue_bg, true);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Private DNS Ad-Blocker (Android 9+)",
                                    "Private DNS Ad-Blocker (Android 9+)",
                                ))
                                .size(14.0)
                                .strong(),
                            );
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Blokir iklan & tracker di level sistem tanpa aplikasi VPN yang boros RAM & baterai.",
                                    "Blocks system-wide ads & trackers natively without VPN apps draining RAM & battery.",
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
                            "AdGuard (Blokir Iklan)",
                            !busy,
                            c.accent_btn,
                        )
                        .on_hover_text("dns.adguard-dns.com")
                        .clicked()
                        {
                            app.trigger_apply_private_dns("hostname", Some("dns.adguard-dns.com"));
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new("AdGuard Family"))
                            .on_hover_text("family.adguard-dns.com")
                            .clicked()
                        {
                            app.trigger_apply_private_dns(
                                "hostname",
                                Some("family.adguard-dns.com"),
                            );
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new("Cloudflare 1.1.1.1"))
                            .on_hover_text("one.one.one.one")
                            .clicked()
                        {
                            app.trigger_apply_private_dns("hostname", Some("one.one.one.one"));
                        }
                        if ui
                            .add_enabled(
                                !busy,
                                egui::Button::new(tr(lang, "Auto (Standar)", "Auto (Default)")),
                            )
                            .clicked()
                        {
                            app.trigger_apply_private_dns("opportunistic", None);
                        }
                    });

                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.custom_dns_input)
                                .desired_width((ui.available_width() - 95.0).max(130.0))
                                .hint_text("dns.nextdns.io / custom DoT host"),
                        );
                        if ui
                            .add_enabled(
                                !busy && !app.custom_dns_input.trim().is_empty(),
                                egui::Button::new(tr(lang, "Terapkan", "Apply")),
                            )
                            .clicked()
                        {
                            let host = app.custom_dns_input.trim().to_string();
                            app.trigger_apply_private_dns("hostname", Some(&host));
                        }
                    });
                });
            });

            ui.add_space(12.0);

            // Row 2: ART App Booster (Setara Samsung Galaxy App Booster — Semua Brand)
            card_frame(c).show(ui, |ui| {
                ui.horizontal(|ui| {
                    tool_icon(ui, ToolIconKind::HistoryClock, 40.0, c.amber, c.amber_bg, true);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("ART App Booster (Native Compiler)")
                                    .size(15.0)
                                    .strong(),
                            );
                            badge(
                                ui,
                                tr(lang, "SETARA GALAXY APP BOOSTER", "LIKE GALAXY APP BOOSTER"),
                                c.amber,
                                c.amber_bg,
                            );
                        });
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Mengompilasi ulang bytecode DEX aplikasi ke kode mesin native (speed-profile + layout) agar buka aplikasi & scroll jauh lebih mulus setelah update OS/app.",
                                "Recompiles app DEX bytecode into native machine code (speed-profile + layouts) for faster launches and smoother scrolling after OS/app updates.",
                            ))
                            .size(12.0)
                            .color(c.text_secondary),
                        );
                    });
                });

                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    if primary_button(
                        ui,
                        c,
                        tr(
                            lang,
                            "⚡ Fast Boost (Top 25 App Terpakai)",
                            "⚡ Fast Boost (Top 25 Used Apps)",
                        ),
                        !busy,
                        c.accent_btn,
                    )
                    .on_hover_text(tr(
                        lang,
                        "Menjalankan `cmd package compile -m speed-profile -f` pada 25 aplikasi user yang paling sering dibuka (~20–60 detik).",
                        "Runs `cmd package compile -m speed-profile -f` on your top 25 most-used user apps (~20–60s).",
                    ))
                    .clicked()
                    {
                        app.trigger_art_boost_fast();
                    }

                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(tr(
                                lang,
                                "Full System Optimize (bg-dexopt-job)",
                                "Full System Optimize (bg-dexopt-job)",
                            )),
                        )
                        .on_hover_text(tr(
                            lang,
                            "Memicu job optimasi ART resmi Android untuk seluruh sistem (bisa memakan 1–4 menit).",
                            "Triggers Android's official system-wide ART background dexopt job (may take 1–4 minutes).",
                        ))
                        .clicked()
                    {
                        app.trigger_art_bg_dexopt();
                    }
                });

                if let Some((done, total, pkg)) = &app.art_boost_progress {
                    ui.add_space(8.0);
                    let frac = if *total > 0 {
                        *done as f32 / *total as f32
                    } else {
                        0.0
                    };
                    ui.add(
                        ProgressBar::new(frac)
                            .desired_height(8.0)
                            .corner_radius(CornerRadius::same(4))
                            .text(format!("{done}/{total} · {pkg}")),
                    );
                }

                if let Some(sum) = &app.last_art_boost {
                    ui.add_space(8.0);
                    subtle_card_frame(c).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            status_dot(ui, c.green, 3.0);
                            ui.label(
                                RichText::new(format!(
                                    "{}{} — {} ({:.1}s)",
                                    sum.mode_label,
                                    if sum.dry_run { " [DRY RUN]" } else { "" },
                                    sum.detail,
                                    sum.duration_ms as f64 / 1000.0
                                ))
                                .size(12.0)
                                .strong()
                                .color(c.green),
                            );
                        });
                    });
                }
            });
        });
}

// ============================================================================
// 2. App Hibernate / Background Restrictor (`appops` + `standby-bucket`)
// ============================================================================

pub fn render_hibernate(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Pinned Bottom Action Bar (always visible!)
    egui::Panel::bottom("tools_hibernate_bottom_bar")
        .frame(
            Frame::new()
                .fill(c.bg_card)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8)),
        )
        .show(ui, |ui| {
            let sel_n = app.selected_hibernate_pkgs.len();
            ui.horizontal_wrapped(|ui| {
                if primary_button(
                    ui,
                    c,
                    &format!(
                        "{} ({sel_n})",
                        tr(lang, "Hibernate Terpilih", "Hibernate Selected")
                    ),
                    !busy && sel_n > 0,
                    c.accent_btn,
                )
                .on_hover_text(tr(
                    lang,
                    "Batasi background (`RUN_IN_BACKGROUND ignore` + `standby-bucket restricted`) tanpa menghapus aplikasi.",
                    "Restrict background execution (`RUN_IN_BACKGROUND ignore` + `standby-bucket restricted`) without uninstalling.",
                ))
                .clicked()
                {
                    let pkgs: Vec<String> = app.selected_hibernate_pkgs.iter().cloned().collect();
                    app.trigger_set_hibernate(pkgs, true);
                }

                if ui
                    .add_enabled(
                        !busy && sel_n > 0,
                        egui::Button::new(format!(
                            "{} ({sel_n})",
                            tr(lang, "Pulihkan Normal", "Restore Normal")
                        )),
                    )
                    .on_hover_text(tr(
                        lang,
                        "Kembalikan izin background normal (`allow` + `active`) 1-klik.",
                        "Restore normal background permission (`allow` + `active`) in 1 click.",
                    ))
                    .clicked()
                {
                    let pkgs: Vec<String> = app.selected_hibernate_pkgs.iter().cloned().collect();
                    app.trigger_set_hibernate(pkgs, false);
                }

                if sel_n > 0 && ui.button(tr(lang, "Reset Pilihan", "Clear")).clicked() {
                    app.selected_hibernate_pkgs.clear();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "WhatsApp, Telegram, Banking & Alarm dikunci otomatis.",
                            "WhatsApp, Telegram, Banking & Alarms are auto-protected.",
                        ))
                        .size(11.0)
                        .color(c.green),
                    );
                });
            });
        });

    // Main Hibernate Content
    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            let total_n = app.hibernate_apps.len();
            let restricted_n = app
                .hibernate_apps
                .iter()
                .filter(|a| a.is_restricted)
                .count();
            let heavy_n = app
                .hibernate_apps
                .iter()
                .filter(|a| a.is_heavy_candidate && !a.is_restricted)
                .count();
            let protected_n = app.hibernate_apps.iter().filter(|a| a.is_protected).count();

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "App Hibernate — Pembatas Background Non-Root",
                        "App Hibernate — Non-Root Background Restrictor",
                    ))
                    .size(15.5)
                    .strong(),
                );
                badge(
                    ui,
                    &format!("{restricted_n} {}", tr(lang, "Ter-hibernate", "Hibernated")),
                    c.green,
                    c.green_bg,
                );
                if heavy_n > 0 {
                    badge(
                        ui,
                        &format!(
                            "{heavy_n} {}",
                            tr(lang, "App Berat Disarankan", "Heavy Suggested")
                        ),
                        c.amber,
                        c.amber_bg,
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr(lang, "Scan Status", "Rescan")))
                        .clicked()
                    {
                        app.trigger_scan_hibernate();
                    }
                    if heavy_n > 0
                        && ui
                            .button(format!(
                                "{} ({heavy_n})",
                                tr(lang, "Pilih App Berat", "Select Heavy Apps")
                            ))
                            .clicked()
                    {
                        for it in &app.hibernate_apps {
                            if it.is_heavy_candidate && !it.is_restricted && !it.is_protected {
                                app.selected_hibernate_pkgs.insert(it.package_name.clone());
                            }
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Filter pills + search
            ui.horizontal_wrapped(|ui| {
                let filters = [
                    (
                        HibernateFilter::All,
                        format!("{} ({total_n})", tr(lang, "Semua", "All")),
                    ),
                    (
                        HibernateFilter::SuggestedHeavy,
                        format!("{} ({heavy_n})", tr(lang, "Disarankan", "Suggested")),
                    ),
                    (
                        HibernateFilter::Hibernated,
                        format!(
                            "{} ({restricted_n})",
                            tr(lang, "Ter-hibernate", "Hibernated")
                        ),
                    ),
                    (
                        HibernateFilter::Protected,
                        format!("{} ({protected_n})", tr(lang, "Dilindungi", "Protected")),
                    ),
                ];
                for (f, lbl) in filters {
                    let sel = app.hibernate_filter == f;
                    if ui.selectable_label(sel, lbl).clicked() {
                        app.hibernate_filter = f;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.hibernate_search)
                            .desired_width(210.0)
                            .hint_text(tr(lang, "Cari aplikasi...", "Search apps...")),
                    );
                });
            });

            ui.add_space(8.0);

            let q = app.hibernate_search.trim().to_lowercase();
            let filtered: Vec<_> = app
                .hibernate_apps
                .iter()
                .filter(|it| match app.hibernate_filter {
                    HibernateFilter::All => true,
                    HibernateFilter::SuggestedHeavy => it.is_heavy_candidate && !it.is_protected,
                    HibernateFilter::Hibernated => it.is_restricted,
                    HibernateFilter::Protected => it.is_protected,
                })
                .filter(|it| {
                    q.is_empty()
                        || it.label.to_lowercase().contains(&q)
                        || it.package_name.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();

            card_frame(c).show(ui, |ui| {
                if filtered.is_empty() {
                    ui.label(
                        RichText::new(if app.hibernate_apps.is_empty() {
                            tr(
                                lang,
                                "Klik 'Scan Status' untuk membaca status background aplikasi.",
                                "Click 'Rescan' to inspect app background permissions.",
                            )
                        } else {
                            tr(
                                lang,
                                "Tidak ada aplikasi yang cocok dengan filter ini.",
                                "No apps match this filter.",
                            )
                        })
                        .color(c.muted),
                    );
                    return;
                }

                let mut single_toggle: Option<(String, bool)> = None;
                TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(Column::exact(28.0))
                    .column(Column::remainder().at_least(210.0))
                    .column(Column::exact(115.0))
                    .column(Column::exact(100.0))
                    .column(Column::exact(105.0))
                    .header(24.0, |mut h| {
                        h.col(|_| {});
                        h.col(|ui| {
                            ui.strong(tr(lang, "Aplikasi", "Application"));
                        });
                        h.col(|ui| {
                            ui.strong("Status");
                        });
                        h.col(|ui| {
                            ui.strong("Bucket");
                        });
                        h.col(|ui| {
                            ui.strong(tr(lang, "Aksi", "Action"));
                        });
                    })
                    .body(|body| {
                        body.rows(30.0, filtered.len(), |mut row| {
                            let item = &filtered[row.index()];
                            row.col(|ui| {
                                if item.is_protected {
                                    ui.label(RichText::new("🔒").size(12.0)).on_hover_text(
                                        item.protect_reason.as_deref().unwrap_or("Protected"),
                                    );
                                } else {
                                    let mut checked =
                                        app.selected_hibernate_pkgs.contains(&item.package_name);
                                    if ui.checkbox(&mut checked, "").changed() {
                                        if checked {
                                            app.selected_hibernate_pkgs
                                                .insert(item.package_name.clone());
                                        } else {
                                            app.selected_hibernate_pkgs.remove(&item.package_name);
                                        }
                                    }
                                }
                            });
                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&item.label).strong().size(12.0));
                                        if item.is_heavy_candidate && !item.is_restricted {
                                            badge(
                                                ui,
                                                tr(lang, "BERAT", "HEAVY"),
                                                c.amber,
                                                c.amber_bg,
                                            );
                                        }
                                    });
                                    ui.label(
                                        RichText::new(&item.package_name)
                                            .monospace()
                                            .size(10.0)
                                            .color(c.muted),
                                    );
                                });
                            });
                            row.col(|ui| {
                                if item.is_protected {
                                    badge(
                                        ui,
                                        tr(lang, "DILINDUNGI", "PROTECTED"),
                                        c.blue,
                                        c.blue_bg,
                                    );
                                } else if item.is_restricted {
                                    badge(
                                        ui,
                                        tr(lang, "HIBERNATED", "HIBERNATED"),
                                        c.green,
                                        c.green_bg,
                                    );
                                } else {
                                    badge(ui, tr(lang, "NORMAL", "NORMAL"), c.muted, c.bg_card_alt);
                                }
                            });
                            row.col(|ui| {
                                ui.label(
                                    RichText::new(&item.standby_bucket)
                                        .monospace()
                                        .size(11.0)
                                        .color(c.text_secondary),
                                );
                            });
                            row.col(|ui| {
                                if item.is_protected {
                                    ui.label(
                                        RichText::new(
                                            item.protect_reason.as_deref().unwrap_or("Locked"),
                                        )
                                        .size(10.0)
                                        .color(c.muted),
                                    );
                                } else if item.is_restricted {
                                    if ui
                                        .add_enabled(
                                            !busy,
                                            egui::Button::new(tr(lang, "Pulihkan", "Wake")).small(),
                                        )
                                        .clicked()
                                    {
                                        single_toggle = Some((item.package_name.clone(), false));
                                    }
                                } else if ui
                                    .add_enabled(!busy, egui::Button::new("Hibernate").small())
                                    .clicked()
                                {
                                    single_toggle = Some((item.package_name.clone(), true));
                                }
                            });
                        });
                    });

                if let Some((pkg, restrict)) = single_toggle {
                    app.trigger_set_hibernate(vec![pkg], restrict);
                }
            });
        });
}

// ============================================================================
// 3. Thermal, Battery & Live CPU Health Monitor
// ============================================================================

pub fn render_health_monitor(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Auto-refresh every 5 seconds while enabled on Health tab
    if app.health_auto_refresh && !busy && app.last_health_poll.elapsed().as_secs() >= 5 {
        app.last_health_poll = std::time::Instant::now();
        app.trigger_scan_health();
    }

    ScrollArea::vertical()
        .id_salt("tools_health_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Monitor Suhu, Kesehatan Baterai & Beban CPU",
                        "Thermal, Battery Health & Live CPU Monitor",
                    ))
                    .size(16.0)
                    .strong(),
                );
                if let Some(rep) = &app.health_report {
                    badge(
                        ui,
                        &format!("{} {}", tr(lang, "Update", "Updated"), rep.scanned_at),
                        c.muted,
                        c.bg_card_alt,
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        c,
                        tr(lang, "Scan Sekarang", "Refresh Now"),
                        !busy,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        app.trigger_scan_health();
                    }
                    ui.checkbox(
                        &mut app.health_auto_refresh,
                        tr(lang, "Auto-Refresh (5 dtk)", "Auto-Refresh (5s)"),
                    );
                });
            });

            ui.add_space(10.0);

            if let Some(rep) = app.health_report.clone() {
                let temp_col = if rep.battery_temp_c >= 42.0 {
                    c.red
                } else if rep.battery_temp_c >= 38.0 {
                    c.amber
                } else {
                    c.green
                };
                let therm_col = match rep.thermal_level {
                    0 => c.green,
                    1 => c.amber,
                    _ => c.red,
                };
                let batt_col = if rep.battery_level <= 15 {
                    c.red
                } else if rep.battery_level <= 30 {
                    c.amber
                } else {
                    c.green
                };

                ui.columns(4, |cols| {
                    kpi_card(
                        &mut cols[0],
                        c,
                        tr(lang, "SUHU PERANGKAT", "TEMPERATURE"),
                        &format!("{:.1} °C", rep.battery_temp_c),
                        if rep.battery_temp_c >= 42.0 {
                            tr(lang, "Panas! Berpotensi throttling", "Hot! Likely throttling")
                        } else if rep.battery_temp_c >= 38.0 {
                            tr(lang, "Hangat — pantau beban CPU", "Warm — watch CPU load")
                        } else {
                            tr(lang, "Sejuk & optimal", "Cool & optimal")
                        },
                        temp_col,
                    );
                    kpi_card(
                        &mut cols[1],
                        c,
                        "THERMAL STATUS",
                        &rep.thermal_status,
                        &format!("Thermal level {}", rep.thermal_level),
                        therm_col,
                    );
                    kpi_card(
                        &mut cols[2],
                        c,
                        tr(lang, "BATERAI", "BATTERY"),
                        &format!("{}% · {}", rep.battery_level, rep.battery_status),
                        &format!("{} · {} mV", rep.battery_health, rep.battery_voltage_mv),
                        batt_col,
                    );
                    let cap_val = rep
                        .charge_counter_mah
                        .map(|m| format!("{m} mAh"))
                        .unwrap_or_else(|| rep.battery_tech.clone());
                    kpi_card(
                        &mut cols[3],
                        c,
                        tr(lang, "MUATAN / TIPE", "CHARGE / TECH"),
                        &cap_val,
                        &rep.battery_tech,
                        c.accent,
                    );
                });

                ui.add_space(12.0);

                // Top CPU Hogs table with inline Force Stop & Hibernate
                card_frame(c).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Proses Pemakan CPU Tertinggi (Real-Time `top`)",
                                "Top CPU-Consuming Processes (Live `top`)",
                            ))
                            .size(14.0)
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Deteksi aplikasi nakal penyebab panas & lag",
                                    "Spot runaway apps causing heat & lag",
                                ))
                                .size(11.0)
                                .color(c.muted),
                            );
                        });
                    });
                    ui.add_space(8.0);

                    if rep.top_cpu.is_empty() {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Tidak ada proses CPU aktif yang terbaca.",
                                "No active CPU processes reported.",
                            ))
                            .color(c.muted),
                        );
                    } else {
                        let mut stop_pkg: Option<String> = None;
                        let mut hib_pkg: Option<String> = None;

                        TableBuilder::new(ui)
                            .striped(true)
                            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                            .column(Column::exact(68.0))
                            .column(Column::exact(58.0))
                            .column(Column::remainder().at_least(200.0))
                            .column(Column::exact(168.0))
                            .header(22.0, |mut h| {
                                h.col(|ui| {
                                    ui.strong("%CPU");
                                });
                                h.col(|ui| {
                                    ui.strong("PID");
                                });
                                h.col(|ui| {
                                    ui.strong(tr(lang, "Aplikasi / Proses", "App / Process"));
                                });
                                h.col(|ui| {
                                    ui.strong(tr(lang, "Tindakan Cepat", "Quick Action"));
                                });
                            })
                            .body(|body| {
                                body.rows(28.0, rep.top_cpu.len(), |mut row| {
                                    let proc = &rep.top_cpu[row.index()];
                                    row.col(|ui| {
                                        let col = if proc.cpu_percent >= 25.0 {
                                            c.red
                                        } else if proc.cpu_percent >= 10.0 {
                                            c.amber
                                        } else {
                                            c.green
                                        };
                                        ui.label(
                                            RichText::new(format!("{:.1}%", proc.cpu_percent))
                                                .monospace()
                                                .strong()
                                                .color(col),
                                        );
                                    });
                                    row.col(|ui| {
                                        ui.label(
                                            RichText::new(proc.pid.to_string())
                                                .monospace()
                                                .size(11.0)
                                                .color(c.muted),
                                        );
                                    });
                                    row.col(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&proc.label).strong().size(12.0),
                                            );
                                            if proc.label != proc.package_name {
                                                ui.label(
                                                    RichText::new(&proc.package_name)
                                                        .monospace()
                                                        .size(10.0)
                                                        .color(c.muted),
                                                );
                                            }
                                        });
                                    });
                                    row.col(|ui| {
                                        if proc.is_protected || !proc.package_name.contains('.') {
                                            badge(
                                                ui,
                                                tr(lang, "SISTEM", "SYSTEM"),
                                                c.muted,
                                                c.bg_card_alt,
                                            );
                                        } else {
                                            if ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new("Force Stop").small(),
                                                )
                                                .clicked()
                                            {
                                                stop_pkg = Some(proc.package_name.clone());
                                            }
                                            if ui
                                                .add_enabled(
                                                    !busy,
                                                    egui::Button::new("Hibernate").small(),
                                                )
                                                .clicked()
                                            {
                                                hib_pkg = Some(proc.package_name.clone());
                                            }
                                        }
                                    });
                                });
                            });

                        if let Some(pkg) = stop_pkg {
                            app.trigger_force_stop_selected(vec![pkg]);
                        }
                        if let Some(pkg) = hib_pkg {
                            app.trigger_set_hibernate(vec![pkg], true);
                        }
                    }
                });
            } else {
                card_frame(c).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Klik 'Scan Sekarang' untuk memantau suhu, baterai, throttling, dan proses CPU aktif.",
                            "Click 'Refresh Now' to inspect temperature, battery health, throttling, and live CPU usage.",
                        ))
                        .color(c.muted),
                    );
                });
            }
        });
}

// ============================================================================
// 4. Deep Junk & Leftover APK Cleaner
// ============================================================================

pub fn render_deep_junk(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let busy = app.is_busy();

    // Pinned Bottom Action Bar
    egui::Panel::bottom("tools_junk_bottom_bar")
        .frame(
            Frame::new()
                .fill(c.bg_card)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8)),
        )
        .show(ui, |ui| {
            let sel_n = app.selected_junk_paths.len();
            let sel_bytes: u64 = app
                .junk_report
                .as_ref()
                .map(|r| {
                    r.items
                        .iter()
                        .filter(|i| app.selected_junk_paths.contains(&i.path))
                        .map(|i| i.size_bytes)
                        .sum()
                })
                .unwrap_or(0);

            ui.horizontal_wrapped(|ui| {
                if primary_button(
                    ui,
                    c,
                    &format!(
                        "{} ({sel_n} • ~{})",
                        tr(lang, "Bersihkan Terpilih", "Clean Selected"),
                        format_bytes(sel_bytes)
                    ),
                    !busy && sel_n > 0,
                    c.danger_btn,
                )
                .clicked()
                {
                    app.trigger_clean_selected_junk();
                }

                if let Some(rep) = &app.junk_report
                    && !rep.items.is_empty()
                {
                    if ui.button(tr(lang, "Pilih Semua", "Select All")).clicked() {
                        for it in &rep.items {
                            app.selected_junk_paths.insert(it.path.clone());
                        }
                    }
                    if sel_n > 0 && ui.button(tr(lang, "Reset", "Clear")).clicked() {
                        app.selected_junk_paths.clear();
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Foto/video galeri & chat utama tidak disentuh — hanya APK sisa, folder Sent/Cache & orphan data.",
                            "Gallery photos & main chats stay untouched — only leftover APKs, Sent/Cache & orphan folders.",
                        ))
                        .size(11.0)
                        .color(c.muted),
                    );
                });
            });
        });

    egui::CentralPanel::default()
        .frame(Frame::NONE)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Deep Junk, Installer APK Sisa & Orphan App Data",
                        "Deep Junk, Leftover APK Installers & Orphan Data",
                    ))
                    .size(15.5)
                    .strong(),
                );
                if let Some(rep) = &app.junk_report {
                    badge(
                        ui,
                        &format!(
                            "{} item · {}",
                            rep.items.len(),
                            format_bytes(rep.total_bytes)
                        ),
                        if rep.total_bytes > 0 {
                            c.amber
                        } else {
                            c.green
                        },
                        if rep.total_bytes > 0 {
                            c.amber_bg
                        } else {
                            c.green_bg
                        },
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        c,
                        tr(lang, "Pindai Sampah & APK", "Scan Junk & APKs"),
                        !busy,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        app.trigger_scan_deep_junk();
                    }
                });
            });

            ui.add_space(8.0);

            if let Some(rep) = app.junk_report.clone() {
                card_frame(c).show(ui, |ui| {
                    if rep.items.is_empty() {
                        ui.horizontal(|ui| {
                            status_dot(ui, c.green, 3.5);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "Bersih! Tidak ditemukan file .apk sisa, cache messenger berat, atau folder orphan.",
                                    "Clean! No leftover .apk installers, heavy messenger caches, or orphan folders found.",
                                ))
                                .color(c.green)
                                .strong(),
                            );
                        });
                        return;
                    }

                    TableBuilder::new(ui)
                        .striped(true)
                        .resizable(true)
                        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                        .column(Column::exact(28.0))
                        .column(Column::remainder().at_least(220.0))
                        .column(Column::exact(135.0))
                        .column(Column::exact(88.0))
                        .column(Column::exact(100.0))
                        .header(24.0, |mut h| {
                            h.col(|_| {});
                            h.col(|ui| {
                                ui.strong(tr(lang, "File / Folder", "File / Folder"));
                            });
                            h.col(|ui| {
                                ui.strong(tr(lang, "Kategori", "Category"));
                            });
                            h.col(|ui| {
                                ui.strong(tr(lang, "Ukuran", "Size"));
                            });
                            h.col(|ui| {
                                ui.strong(tr(lang, "Tanggal", "Modified"));
                            });
                        })
                        .body(|body| {
                            body.rows(30.0, rep.items.len(), |mut row| {
                                let item = &rep.items[row.index()];
                                row.col(|ui| {
                                    let mut checked =
                                        app.selected_junk_paths.contains(&item.path);
                                    if ui.checkbox(&mut checked, "").changed() {
                                        if checked {
                                            app.selected_junk_paths.insert(item.path.clone());
                                        } else {
                                            app.selected_junk_paths.remove(&item.path);
                                        }
                                    }
                                });
                                row.col(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&item.label).strong().size(12.0));
                                        ui.label(
                                            RichText::new(&item.path)
                                                .monospace()
                                                .size(10.0)
                                                .color(c.muted),
                                        );
                                    });
                                });
                                row.col(|ui| {
                                    let (fg, bg) = match item.kind {
                                        JunkItemKind::LeftoverApk => (c.amber, c.amber_bg),
                                        JunkItemKind::MessengerJunk => (c.blue, c.blue_bg),
                                        JunkItemKind::OrphanAppData => (c.red, c.red_bg),
                                    };
                                    badge(ui, item.kind.label(lang), fg, bg);
                                });
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(format_bytes(item.size_bytes))
                                            .monospace()
                                            .strong()
                                            .color(c.amber),
                                    );
                                });
                                row.col(|ui| {
                                    let d = if item.modified_epoch > 0 {
                                        format_epoch_date(item.modified_epoch)
                                    } else {
                                        "Folder".into()
                                    };
                                    ui.label(RichText::new(d).size(11.0).color(c.muted));
                                });
                            });
                        });
                });
            } else {
                card_frame(c).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Klik 'Pindai Sampah & APK' untuk mendeteksi file installer .apk sisa di Download/WhatsApp, folder Sent/Cache messenger, dan folder sisa aplikasi yang sudah dihapus.",
                            "Click 'Scan Junk & APKs' to detect leftover .apk installers in Download/WhatsApp, messenger Sent/Cache folders, and orphaned app data folders.",
                        ))
                        .color(c.muted),
                    );
                });
            }
        });
}
