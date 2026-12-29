use crate::app::{ActiveTab, ColkeApp};
use crate::i18n::{Language, tr};
use crate::models::{
    KpiScope, OptimizationStats, SafetyTier, WinCategory, format_bytes, format_bytes_or_zero,
};
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, paint_mini_icon, primary_button, status_dot,
    subtle_card_frame, tool_icon,
};
use egui::{
    Color32, CornerRadius, CursorIcon, Frame, Margin, Pos2, ProgressBar, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};

fn violet_color(c: &ThemeColors) -> Color32 {
    if c.dark {
        Color32::from_rgb(176, 144, 240)
    } else {
        Color32::from_rgb(112, 76, 178)
    }
}

fn violet_bg(c: &ThemeColors) -> Color32 {
    if c.dark {
        Color32::from_rgb(42, 30, 62)
    } else {
        Color32::from_rgb(236, 230, 247)
    }
}

fn gold_color(c: &ThemeColors) -> Color32 {
    if c.dark {
        Color32::from_rgb(248, 198, 78)
    } else {
        Color32::from_rgb(186, 122, 16)
    }
}

fn gold_bg(c: &ThemeColors) -> Color32 {
    if c.dark {
        Color32::from_rgb(56, 44, 16)
    } else {
        Color32::from_rgb(252, 242, 214)
    }
}

/// Compact trophy/win pill in the top navigation bar — 1-click access to the Victory KPI Modal from any tab.
pub fn render_top_kpi_pill(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;
    let total = app.history.total_kpi();
    let has_win = total.has_any_win();

    let label = if total.total_reclaimed_bytes() > 0 {
        format!("+{}", format_bytes(total.total_reclaimed_bytes()))
    } else if total.bloat_packages_removed > 0 {
        format!("{} pkg", total.bloat_packages_removed)
    } else {
        "KPI".to_string()
    };

    let (fg, bg, border) = if has_win {
        (c.green, c.green_bg, c.green_border)
    } else {
        (c.amber, c.amber_bg, c.amber_border)
    };

    let w = (label.len() as f32 * 6.8 + 30.0).clamp(58.0, 108.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let resp = resp.on_hover_text(if has_win {
        tr(
            lang,
            "Anda Menang Banyak!! Klik untuk melihat ringkasan KPI penghematan storage, cache, RAM & bloatware.",
            "Big Win!! Click to open your Storage, Cache, RAM & Bloatware KPI Victory Dashboard.",
        )
    } else {
        tr(
            lang,
            "Buka Dashboard KPI Kemenangan Optimasi ColkeApp.",
            "Open ColkeApp Optimization Victory KPI Dashboard.",
        )
    });

    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let p = ui.painter();
    p.rect_filled(
        rect,
        CornerRadius::same(7),
        if resp.hovered() {
            bg.linear_multiply(1.08)
        } else {
            bg
        },
    );
    p.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(if resp.hovered() { 1.4 } else { 1.0 }, border),
        StrokeKind::Inside,
    );

    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 12.5, rect.center().y),
        Vec2::splat(13.0),
    );
    paint_mini_icon(p, icon_rect, ToolIconKind::Trophy, fg);

    p.text(
        Pos2::new(rect.left() + 23.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.0),
        fg,
    );

    if resp.clicked() {
        app.kpi_scope = if app
            .active_device_info
            .as_ref()
            .is_some_and(|d| app.history.device_kpi(&d.serial).has_any_win())
        {
            KpiScope::ActiveDevice
        } else {
            KpiScope::AllDevices
        };
        app.show_kpi_modal = true;
    }
}

/// Compact, high-impact "Anda Menang Banyak!!" Studio Victory Banner for Device Check & History tabs.
pub fn render_victory_banner(app: &mut ColkeApp, ui: &mut Ui, prefer_active_device: bool) {
    let c = app.colors();
    let lang = app.settings.language;

    let active_serial = app.active_device_info.as_ref().map(|d| d.serial.clone());
    let active_name = app
        .active_device_info
        .as_ref()
        .map(|d| d.friendly_title())
        .unwrap_or_default();

    let device_stats = active_serial
        .as_deref()
        .map(|s| app.history.device_kpi(s))
        .unwrap_or_default();
    let all_stats = app.history.total_kpi();

    let (stats, scope_label, chosen_scope) = if prefer_active_device && device_stats.has_any_win() {
        (device_stats, active_name.clone(), KpiScope::ActiveDevice)
    } else if all_stats.has_any_win() {
        let dev_n = app.history.devices.len().max(1);
        let lbl = if dev_n == 1 {
            app.history
                .devices
                .values()
                .next()
                .map(|d| d.friendly_name())
                .unwrap_or_else(|| tr(lang, "Semua Perangkat", "All Devices").to_string())
        } else {
            format!("{dev_n} {}", tr(lang, "Perangkat", "Devices"))
        };
        (all_stats, lbl, KpiScope::AllDevices)
    } else {
        // Brand-new user with zero recorded wins: show compact "Potential Win" teaser ONLY when connected
        if app.active_device_info.is_some() && !app.packages.is_empty() {
            render_potential_win_teaser(app, ui, &c, lang);
            ui.add_space(10.0);
        }
        return;
    };

    let rank = stats.rank_tier();
    let hero_fill = if c.dark {
        Color32::from_rgb(19, 43, 35)
    } else {
        Color32::from_rgb(233, 246, 239)
    };
    let hero_border = if c.dark {
        Color32::from_rgb(44, 122, 92)
    } else {
        Color32::from_rgb(104, 180, 140)
    };

    let mut open_modal = false;
    let mut copy_report = false;

    let outer = Frame::new()
        .fill(hero_fill)
        .stroke(Stroke::new(1.3, hero_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            // Header Row: Trophy + "Anda Menang Banyak!!" + Rank + Quick Actions
            ui.horizontal(|ui| {
                tool_icon(
                    ui,
                    ToolIconKind::Trophy,
                    38.0,
                    gold_color(&c),
                    gold_bg(&c),
                    true,
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(tr(lang, "Anda Menang Banyak!!", "You Won Big!!"))
                                .size(15.5)
                                .strong()
                                .color(c.text),
                        );
                        badge(ui, rank.badge(lang), gold_color(&c), gold_bg(&c));
                        badge(ui, &scope_label, c.green, c.bg_card);
                    });
                    ui.label(
                        RichText::new(stats.real_world_equivalent(lang))
                            .size(11.5)
                            .color(c.text_secondary),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Detail KPI ->", "KPI Details ->"),
                        true,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        open_modal = true;
                    }
                    if ui
                        .button(tr(lang, "Salin", "Copy"))
                        .on_hover_text(tr(
                            lang,
                            "Salin ringkasan kemenangan KPI untuk dibagikan",
                            "Copy victory KPI summary to share",
                        ))
                        .clicked()
                    {
                        copy_report = true;
                    }
                });
            });

            ui.add_space(10.0);

            // 4 Proportional Compact KPI Tiles in 1 Row
            ui.columns(4, |cols| {
                // Tile 1 (Featured): Total Reclaimed Hero
                let featured_bg = if c.dark {
                    Color32::from_rgb(27, 94, 68)
                } else {
                    Color32::from_rgb(30, 67, 53)
                };
                Frame::new()
                    .fill(featured_bg)
                    .stroke(Stroke::new(1.0, c.green_border))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(11, 8))
                    .show(&mut cols[0], |ui| {
                        ui.set_min_height(64.0);
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(tr(lang, "TOTAL DISELAMATKAN", "TOTAL RECLAIMED"))
                                .size(9.8)
                                .strong()
                                .color(Color32::from_rgb(184, 232, 208)),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format_bytes_or_zero(stats.total_reclaimed_bytes()))
                                .size(19.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} {} • {}",
                                stats.total_sessions().max(1),
                                tr(lang, "aksi", "runs"),
                                tr(lang, "Storage + RAM", "Storage + RAM")
                            ))
                            .size(10.5)
                            .color(Color32::from_rgb(208, 240, 224)),
                        );
                    });

                // Tile 2: Cache Cleared
                let cache_sub = if stats.best_cache_bytes > 0 {
                    format!(
                        "{} {} • {}: {}",
                        stats.cache_sessions.max(1),
                        tr(lang, "sesi", "runs"),
                        tr(lang, "Rekor", "Max"),
                        format_bytes(stats.best_cache_bytes)
                    )
                } else {
                    tr(lang, "Siap dibersihkan di Tools", "Ready in Tools").to_string()
                };
                compact_win_tile(
                    &mut cols[1],
                    &c,
                    tr(lang, "CACHE DIBUANG", "CACHE CLEARED"),
                    &format_bytes_or_zero(stats.cache_bytes_freed),
                    &cache_sub,
                    c.green,
                );

                // Tile 3: Memory / RAM Freed
                let ram_sub = match (stats.best_ram_before_pct, stats.best_ram_after_pct) {
                    (Some(b), Some(a)) if b > a => format!("RAM {b}% -> {a}% (-{}%)", b - a),
                    _ if stats.memory_sessions > 0 => {
                        format!(
                            "{} {}",
                            stats.memory_sessions,
                            tr(lang, "sesi RAM", "RAM runs")
                        )
                    }
                    _ => tr(lang, "Siap optimasi di Tools", "Ready in Tools").to_string(),
                };
                compact_win_tile(
                    &mut cols[2],
                    &c,
                    tr(lang, "MEMORY SAMPAH", "MEMORY FREED"),
                    &format_bytes_or_zero(stats.ram_bytes_freed),
                    &ram_sub,
                    c.blue,
                );

                // Tile 4: Bloatware Vanished (+ Media/Boost footnote)
                let bloat_val = if stats.bloat_bytes_freed > 0 {
                    format_bytes(stats.bloat_bytes_freed)
                } else if stats.bloat_packages_removed > 0 {
                    format!(
                        "{} {}",
                        stats.bloat_packages_removed,
                        tr(lang, "paket", "pkgs")
                    )
                } else {
                    "0 MB".to_string()
                };
                let mut bloat_parts = Vec::new();
                if stats.bloat_packages_removed > 0 {
                    bloat_parts.push(format!(
                        "{} {}",
                        stats.bloat_packages_removed,
                        tr(lang, "paket", "pkgs")
                    ));
                }
                if stats.files_and_junk_bytes() > 0 {
                    bloat_parts.push(format!(
                        "+{} file",
                        format_bytes(stats.files_and_junk_bytes())
                    ));
                } else if stats.art_apps_boosted > 0 {
                    bloat_parts.push(format!("{} ART", stats.art_apps_boosted));
                } else if stats.apps_hibernated > 0 {
                    bloat_parts.push(format!("{} hib", stats.apps_hibernated));
                }
                let bloat_sub = if bloat_parts.is_empty() {
                    tr(
                        lang,
                        "Buka Presets untuk debloat",
                        "Open Presets to debloat",
                    )
                    .to_string()
                } else {
                    bloat_parts.join(" • ")
                };
                compact_win_tile(
                    &mut cols[3],
                    &c,
                    tr(lang, "BLOATWARE LENYAP", "BLOATWARE GONE"),
                    &bloat_val,
                    &bloat_sub,
                    c.amber,
                );
            });
        });

    // Sleek glowing emerald bar along the left edge
    let r = outer.response.rect;
    let bar = Rect::from_min_max(
        Pos2::new(r.left() + 1.0, r.top() + 14.0),
        Pos2::new(r.left() + 4.5, r.bottom() - 14.0),
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::same(2), c.green);

    if copy_report {
        ui.ctx()
            .copy_text(stats.share_card_text(&scope_label, lang));
        app.toast = Some((
            tr(
                lang,
                "Kartu KPI 'Anda Menang Banyak!!' disalin ke clipboard!",
                "'You Won Big!!' KPI card copied to clipboard!",
            )
            .to_string(),
            c.green,
        ));
    }
    if open_modal {
        app.kpi_scope = chosen_scope;
        app.show_kpi_modal = true;
    }

    ui.add_space(10.0);
}

fn compact_win_tile(
    ui: &mut Ui,
    c: &ThemeColors,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
) {
    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_min_height(64.0);
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                status_dot(ui, accent, 3.0);
                ui.label(RichText::new(title).size(9.8).strong().color(c.muted));
            });
            ui.add_space(2.0);
            ui.label(RichText::new(value).size(17.5).strong().color(accent));
            ui.label(RichText::new(subtitle).size(10.5).color(c.text_secondary));
        });
}

fn render_potential_win_teaser(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let safe_bloat: Vec<_> = app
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
    if safe_bloat.is_empty() {
        return;
    }
    let est_bytes: u64 = safe_bloat.iter().map(|p| p.apk_size_bytes).sum();
    let mut jump_presets = false;
    let mut jump_tools = false;

    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.green_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(13, 9))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                tool_icon(
                    ui,
                    ToolIconKind::Trophy,
                    32.0,
                    gold_color(c),
                    gold_bg(c),
                    false,
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge(
                            ui,
                            tr(lang, "POTENSI MENANG BANYAK", "WIN POTENTIAL"),
                            c.green,
                            c.green_bg,
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} {}{}",
                                safe_bloat.len(),
                                tr(lang, "bloatware aman siap dibersihkan", "safe bloat apps ready to clean"),
                                if est_bytes > 0 {
                                    format!(" (~{})", format_bytes(est_bytes))
                                } else {
                                    String::new()
                                }
                            ))
                            .size(12.5)
                            .strong()
                            .color(c.text),
                        );
                    });
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Bersihkan bloatware, cache, dan RAM sekarang untuk membuka papan KPI kemenangan Anda!",
                            "Clean bloatware, cache, and RAM now to unlock your Victory KPI Dashboard!",
                        ))
                        .size(11.0)
                        .color(c.muted),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(tr(lang, "Bersihkan Cache ->", "Clean Cache ->"))
                        .clicked()
                    {
                        jump_tools = true;
                    }
                    if primary_button(
                        ui,
                        c,
                        tr(lang, "Mulai Debloat ->", "Start Debloat ->"),
                        true,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        jump_presets = true;
                    }
                });
            });
        });

    if jump_presets {
        app.active_tab = ActiveTab::Presets;
    } else if jump_tools {
        app.active_tab = ActiveTab::Tools;
        app.tools_subtab = crate::app::ToolsSubTab::Cache;
    }
}

/// Full interactive "Anda Menang Banyak!!" Victory KPI Modal with visual breakdown bar,
/// 2x3 KPI cards, recent win milestones timeline, and 1-click Shareable Victory Card.
pub fn render_kpi_modal(app: &mut ColkeApp, ctx: &egui::Context, backdrop_id: egui::Id) {
    if !app.show_kpi_modal {
        return;
    }
    let c = app.colors();
    let lang = app.settings.language;
    app.render_backdrop(ctx, backdrop_id);

    let active_device = app
        .active_device_info
        .as_ref()
        .map(|d| (d.serial.clone(), d.friendly_title()));
    if active_device.is_none() {
        app.kpi_scope = KpiScope::AllDevices;
    }

    let (stats, scope_label): (OptimizationStats, String) = match (app.kpi_scope, &active_device) {
        (KpiScope::ActiveDevice, Some((serial, title))) => {
            (app.history.device_kpi(serial), title.clone())
        }
        _ => {
            let count = app.history.devices.len();
            let lbl = if count <= 1 {
                app.history
                    .devices
                    .values()
                    .next()
                    .map(|d| d.friendly_name())
                    .or_else(|| active_device.as_ref().map(|(_, t)| t.clone()))
                    .unwrap_or_else(|| tr(lang, "Semua Perangkat", "All Devices").to_string())
            } else {
                format!(
                    "{count} {}",
                    tr(lang, "Perangkat Android", "Android Devices")
                )
            };
            (app.history.total_kpi(), lbl)
        }
    };

    let rank = stats.rank_tier();
    let mut close = false;
    let mut copied = false;
    let mut go_tools = false;

    egui::Window::new(tr(
        lang,
        "KPI Kemenangan — Anda Menang Banyak!!",
        "Victory KPI — You Won Big!!",
    ))
    .order(egui::Order::Foreground)
    .collapsible(false)
    .resizable(false)
    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
    .default_width(700.0)
    .show(ctx, |ui| {
        let max_h = (ctx.content_rect().height() * 0.80).clamp(380.0, 620.0);
        ScrollArea::vertical()
            .id_salt("kpi_victory_modal_scroll")
            .max_height(max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                // 1. Top Celebration Header + Scope Switcher
                ui.horizontal(|ui| {
                    tool_icon(
                        ui,
                        ToolIconKind::Trophy,
                        44.0,
                        gold_color(&c),
                        gold_bg(&c),
                        true,
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(rank.title(lang))
                                    .size(16.5)
                                    .strong()
                                    .color(c.text),
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            badge(ui, rank.badge(lang), gold_color(&c), gold_bg(&c));
                            badge(ui, &scope_label, c.green, c.green_bg);
                            if !stats.last_win_timestamp.is_empty() {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        tr(lang, "Update", "Updated"),
                                        stats.last_win_timestamp
                                    ))
                                    .size(11.0)
                                    .color(c.muted),
                                );
                            }
                        });
                    });

                    if let Some((_, dev_title)) = &active_device {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let all_lbl = format!(
                                "{} ({})",
                                tr(lang, "Semua HP", "All"),
                                app.history.devices.len().max(1)
                            );
                            ui.selectable_value(
                                &mut app.kpi_scope,
                                KpiScope::AllDevices,
                                all_lbl,
                            );
                            let short_dev = if dev_title.len() > 14 {
                                format!("{}...", &dev_title[..12])
                            } else {
                                dev_title.clone()
                            };
                            ui.selectable_value(
                                &mut app.kpi_scope,
                                KpiScope::ActiveDevice,
                                short_dev,
                            );
                        });
                    }
                });

                ui.add_space(12.0);

                // 2. Hero Victory Panel + Custom Stacked Breakdown Bar
                let hero_bg = if c.dark {
                    Color32::from_rgb(20, 56, 43)
                } else {
                    Color32::from_rgb(28, 64, 50)
                };
                Frame::new()
                    .fill(hero_bg)
                    .stroke(Stroke::new(1.2, c.green_border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "TOTAL RUANG & MEMORI SAMPAH DIBUANG",
                                        "TOTAL STORAGE & JUNK MEMORY RECLAIMED",
                                    ))
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(176, 228, 202)),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format_bytes_or_zero(
                                        stats.total_reclaimed_bytes(),
                                    ))
                                    .size(30.0)
                                    .strong()
                                    .color(Color32::WHITE),
                                );
                                ui.label(
                                    RichText::new(stats.real_world_equivalent(lang))
                                        .size(12.0)
                                        .color(Color32::from_rgb(212, 240, 226)),
                                );
                            });

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_width(175.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} ({:.0}%)",
                                                rank.badge(lang),
                                                rank.progress * 100.0
                                            ))
                                            .size(10.5)
                                            .strong()
                                            .color(Color32::from_rgb(252, 214, 114)),
                                        );
                                        ui.add_space(4.0);
                                        ui.add(
                                            ProgressBar::new(rank.progress)
                                                .desired_height(7.0)
                                                .corner_radius(CornerRadius::same(4))
                                                .fill(Color32::from_rgb(92, 224, 162)),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} {} • {} {}",
                                                stats.total_sessions(),
                                                tr(lang, "sesi optimasi", "opt sessions"),
                                                stats.bloat_packages_removed,
                                                tr(lang, "bloat lenyap", "bloat gone")
                                            ))
                                            .size(10.5)
                                            .color(Color32::from_rgb(184, 224, 204)),
                                        );
                                    });
                                },
                            );
                        });

                        ui.add_space(12.0);
                        render_stacked_reclaim_bar(ui, &c, lang, &stats);
                    });

                ui.add_space(12.0);

                // 3. 2x3 Proportional KPI Cards Grid
                ui.columns(3, |cols| {
                    // Card 1: Cache Cleared
                    let cache_detail = if stats.best_cache_bytes > 0 {
                        format!(
                            "{} {} • {}: {}",
                            stats.cache_sessions.max(1),
                            tr(lang, "sesi", "sessions"),
                            tr(lang, "Rekor", "Record"),
                            format_bytes(stats.best_cache_bytes)
                        )
                    } else {
                        tr(lang, "Belum ada sesi cache", "No cache sessions yet").to_string()
                    };
                    kpi_detail_card(
                        &mut cols[0],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::Cache,
                            title: tr(lang, "Cache Berhasil Dibuang", "Cache Cleared"),
                            value: &format_bytes_or_zero(stats.cache_bytes_freed),
                            detail: &cache_detail,
                            accent: c.green,
                            icon_bg: c.green_bg,
                        },
                    );

                    // Card 2: Memory / RAM Freed
                    let ram_detail = match (stats.best_ram_before_pct, stats.best_ram_after_pct) {
                        (Some(b), Some(a)) if b > a => format!(
                            "RAM {b}% -> {a}% (-{}%) • {} {}",
                            b - a,
                            stats.memory_sessions.max(1),
                            tr(lang, "sesi", "runs")
                        ),
                        _ if stats.memory_sessions > 0 => format!(
                            "{} {} • {}: {}",
                            stats.memory_sessions,
                            tr(lang, "sesi", "sessions"),
                            tr(lang, "Rekor", "Max"),
                            format_bytes_or_zero(stats.best_ram_bytes)
                        ),
                        _ => tr(lang, "Belum ada sesi RAM", "No RAM sessions yet").to_string(),
                    };
                    kpi_detail_card(
                        &mut cols[1],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::Memory,
                            title: tr(lang, "Memory Sampah Dibuang", "Junk Memory Freed"),
                            value: &format_bytes_or_zero(stats.ram_bytes_freed),
                            detail: &ram_detail,
                            accent: c.blue,
                            icon_bg: c.blue_bg,
                        },
                    );

                    // Card 3: Bloatware Vanished
                    let bloat_val = if stats.bloat_bytes_freed > 0 {
                        format_bytes(stats.bloat_bytes_freed)
                    } else if stats.bloat_packages_removed > 0 {
                        format!(
                            "{} {}",
                            stats.bloat_packages_removed,
                            tr(lang, "paket", "pkgs")
                        )
                    } else {
                        "0 MB".to_string()
                    };
                    let bloat_detail = format!(
                        "{} {} • {} APK backup",
                        stats.bloat_packages_removed,
                        tr(lang, "bloatware lenyap", "bloat removed"),
                        stats.apk_backups_saved
                    );
                    kpi_detail_card(
                        &mut cols[2],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::ShieldCheck,
                            title: tr(lang, "Bloatware Lenyap", "Bloatware Removed"),
                            value: &bloat_val,
                            detail: &bloat_detail,
                            accent: c.amber,
                            icon_bg: c.amber_bg,
                        },
                    );
                });

                ui.add_space(8.0);

                ui.columns(3, |cols| {
                    // Card 4: Media & Deep Junk
                    let files_detail = format!(
                        "{} {} • {} backup",
                        stats.files_and_junk_count(),
                        tr(lang, "file/item dibuang", "files/items cleaned"),
                        stats.media_files_backed_up
                    );
                    kpi_detail_card(
                        &mut cols[0],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::Media,
                            title: tr(lang, "File Media & Deep Junk", "Media & Deep Junk"),
                            value: &format_bytes_or_zero(stats.files_and_junk_bytes()),
                            detail: &files_detail,
                            accent: violet_color(&c),
                            icon_bg: violet_bg(&c),
                        },
                    );

                    // Card 5: ART App Booster & Tune-Up
                    let art_detail = format!(
                        "{} {} • {} Tune-Up",
                        stats.art_sessions,
                        tr(lang, "sesi ART", "ART runs"),
                        stats.tune_applied_count
                    );
                    kpi_detail_card(
                        &mut cols[1],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::Bolt,
                            title: "ART App Booster",
                            value: &format!("{} {}", stats.art_apps_boosted, tr(lang, "app", "apps")),
                            detail: &art_detail,
                            accent: c.accent,
                            icon_bg: c.green_bg,
                        },
                    );

                    // Card 6: App Hibernate
                    kpi_detail_card(
                        &mut cols[2],
                        &c,
                        &KpiDetailSpec {
                            icon: ToolIconKind::HardDrive,
                            title: "App Hibernate",
                            value: &format!("{} {}", stats.apps_hibernated, tr(lang, "app", "apps")),
                            detail: tr(
                                lang,
                                "Aplikasi background dibekukan",
                                "Background apps hibernated",
                            ),
                            accent: c.green,
                            icon_bg: c.green_bg,
                        },
                    );
                });

                ui.add_space(12.0);

                // 4. Recent Optimization Wins Timeline
                card_frame(&c).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Riwayat Kemenangan Terbaru",
                                "Recent Optimization Wins",
                            ))
                            .size(13.5)
                            .strong()
                            .color(c.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            badge(
                                ui,
                                &format!("{} {}", stats.recent_wins.len(), tr(lang, "catatan", "entries")),
                                c.accent,
                                c.blue_bg,
                            );
                        });
                    });
                    ui.add_space(6.0);

                    if stats.recent_wins.is_empty() {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Belum ada catatan kemenangan. Jalankan Debloat, Cache Cleaner, Memory Cleaner, atau ART Booster untuk mengisi papan ini!",
                                "No wins recorded yet. Run Debloat, Cache Cleaner, Memory Cleaner, or ART Booster to light up this board!",
                            ))
                            .size(12.0)
                            .color(c.muted),
                        );
                    } else {
                        ScrollArea::vertical()
                            .id_salt("kpi_recent_wins_scroll")
                            .max_height(132.0)
                            .show(ui, |ui| {
                                for win in stats.recent_wins.iter().take(10) {
                                    let (fg, bg) = category_colors(&c, win.category);
                                    subtle_card_frame(&c).show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            badge(ui, win.category.label(lang), fg, bg);
                                            ui.label(
                                                RichText::new(&win.headline)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(c.text),
                                            );
                                            ui.label(
                                                RichText::new(format!("• {}", win.detail))
                                                    .size(11.0)
                                                    .color(c.text_secondary),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(&win.timestamp)
                                                            .monospace()
                                                            .size(10.0)
                                                            .color(c.muted),
                                                    );
                                                    ui.label(
                                                        RichText::new(&win.device_name)
                                                            .size(10.5)
                                                            .color(c.muted),
                                                    );
                                                },
                                            );
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                            });
                    }
                });
            });

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(8.0);

        // Footer Actions
        ui.horizontal(|ui| {
            if primary_button(
                ui,
                &c,
                tr(
                    lang,
                    "Salin Kartu Kemenangan (Share)",
                    "Copy Victory Card (Share)",
                ),
                stats.has_any_win(),
                c.green,
            )
            .clicked()
            {
                ctx.copy_text(stats.share_card_text(&scope_label, lang));
                copied = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr(lang, "Tutup", "Close")).clicked() {
                    close = true;
                }
                if primary_button(
                    ui,
                    &c,
                    tr(lang, "Optimasi Lagi di Tools ->", "Optimize More in Tools ->"),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    go_tools = true;
                    close = true;
                }
            });
        });
    });

    if copied {
        app.toast = Some((
            tr(
                lang,
                "Kartu KPI 'Anda Menang Banyak!!' disalin ke clipboard (siap share)!",
                "'You Won Big!!' Victory KPI Card copied to clipboard!",
            )
            .to_string(),
            c.green,
        ));
    }
    if go_tools {
        app.active_tab = ActiveTab::Tools;
    }
    if close {
        app.show_kpi_modal = false;
    }
}

struct KpiDetailSpec<'a> {
    icon: ToolIconKind,
    title: &'a str,
    value: &'a str,
    detail: &'a str,
    accent: Color32,
    icon_bg: Color32,
}

fn kpi_detail_card(ui: &mut Ui, c: &ThemeColors, spec: &KpiDetailSpec<'_>) {
    card_frame(c).show(ui, |ui| {
        ui.set_min_height(86.0);
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            tool_icon(ui, spec.icon, 32.0, spec.accent, spec.icon_bg, true);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.label(RichText::new(spec.title).size(11.0).strong().color(c.muted));
                ui.label(
                    RichText::new(spec.value)
                        .size(18.0)
                        .strong()
                        .color(spec.accent),
                );
            });
        });
        ui.add_space(5.0);
        ui.label(
            RichText::new(spec.detail)
                .size(11.0)
                .color(c.text_secondary),
        );
    });
}

fn render_stacked_reclaim_bar(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    stats: &OptimizationStats,
) {
    let segs = [
        (
            tr(lang, "Cache", "Cache"),
            stats.cache_bytes_freed,
            Color32::from_rgb(86, 224, 158),
        ),
        (
            tr(lang, "Bloatware", "Bloatware"),
            stats.bloat_bytes_freed,
            Color32::from_rgb(246, 184, 72),
        ),
        (
            tr(lang, "Memory (RAM)", "Memory (RAM)"),
            stats.ram_bytes_freed,
            Color32::from_rgb(108, 194, 244),
        ),
        (
            tr(lang, "Media & Junk", "Media & Junk"),
            stats.files_and_junk_bytes(),
            Color32::from_rgb(196, 156, 248),
        ),
    ];

    let total = stats.total_reclaimed_bytes();
    let (bar_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(
        bar_rect,
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(255, 255, 255, 28),
    );

    if total > 0 {
        let mut cursor_x = bar_rect.left();
        let active_segs: Vec<_> = segs.iter().filter(|(_, b, _)| *b > 0).collect();
        for (idx, (_, bytes, col)) in active_segs.iter().enumerate() {
            let frac = (*bytes as f32 / total as f32).clamp(0.0, 1.0);
            let seg_w = if idx + 1 == active_segs.len() {
                (bar_rect.right() - cursor_x).max(0.0)
            } else {
                (bar_rect.width() * frac)
                    .max(6.0)
                    .min(bar_rect.right() - cursor_x)
            };
            let sr =
                Rect::from_min_size(Pos2::new(cursor_x, bar_rect.top()), Vec2::new(seg_w, 10.0));
            p.rect_filled(sr, CornerRadius::same(4), *col);
            cursor_x += seg_w + 1.5;
            if cursor_x >= bar_rect.right() {
                break;
            }
        }
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (lbl, bytes, col) in segs {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                status_dot(ui, col, 3.0);
                ui.label(
                    RichText::new(format!("{lbl}: {}", format_bytes_or_zero(bytes)))
                        .size(11.0)
                        .color(if bytes > 0 {
                            Color32::from_rgb(232, 246, 238)
                        } else {
                            Color32::from_rgb(164, 200, 182)
                        }),
                );
            });
        }
        let _ = c;
    });
}

fn category_colors(c: &ThemeColors, cat: WinCategory) -> (Color32, Color32) {
    match cat {
        WinCategory::Cache => (c.green, c.green_bg),
        WinCategory::Memory => (c.blue, c.blue_bg),
        WinCategory::Debloat => (c.amber, c.amber_bg),
        WinCategory::Media | WinCategory::Junk => (violet_color(c), violet_bg(c)),
        WinCategory::ArtBoost | WinCategory::TuneUp => (c.accent, c.green_bg),
        WinCategory::Hibernate => (c.green, c.green_bg),
    }
}
