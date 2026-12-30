use crate::app::{ColkeApp, ExperimentalRomFilter, ExperimentalSubTab};
use crate::experimental::{
    CustomRomReport, ExperimentalDeviceProfile, GkiStatus, RomCategory, RomRepoMatch,
    RomSupportStatus, oem_bootloader_guidance,
};
use crate::i18n::{Language, tr};
use crate::models::AdbConnectionState;
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, primary_button, section_kicker, status_dot,
    stb_view, subtle_card_frame, tool_icon,
};
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    // Top mode switcher inside Experimental Lab: Android Custom ROM vs STB Server & CasaOS
    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(ui, "EXPERIMENTAL LAB", c.amber, c.amber_bg);
                ui.add_space(6.0);

                let rom_active = app.experimental_subtab == ExperimentalSubTab::AndroidRom;
                let stb_active = app.experimental_subtab == ExperimentalSubTab::StbServer;

                if ui
                    .selectable_label(
                        rom_active,
                        RichText::new(tr(
                            lang,
                            "Android Custom ROM & SoC",
                            "Android Custom ROM & SoC",
                        ))
                        .size(12.5)
                        .strong(),
                    )
                    .clicked()
                {
                    app.experimental_subtab = ExperimentalSubTab::AndroidRom;
                }
                ui.separator();
                if ui
                    .selectable_label(
                        stb_active,
                        RichText::new(tr(
                            lang,
                            "STB Armbian Server (HG680-P / B860H)",
                            "STB Armbian Server (HG680-P / B860H)",
                        ))
                        .size(12.5)
                        .strong(),
                    )
                    .clicked()
                {
                    app.experimental_subtab = ExperimentalSubTab::StbServer;
                }
                badge(ui, "PHASE 1+2", c.green, c.green_bg);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let hide_hint = if cfg!(target_os = "macos") {
                        tr(lang, "Sembunyikan (Cmd+Shift+X)", "Hide (Cmd+Shift+X)")
                    } else {
                        tr(lang, "Sembunyikan (Ctrl+Shift+X)", "Hide (Ctrl+Shift+X)")
                    };
                    if ui
                        .button(tr(lang, "Sembunyikan", "Hide"))
                        .on_hover_text(hide_hint)
                        .clicked()
                    {
                        app.toggle_experimental_mode();
                    }
                });
            });
        });

    ui.add_space(8.0);

    if app.experimental_subtab == ExperimentalSubTab::StbServer {
        stb_view::render(app, ui);
        return;
    }

    let is_connected = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Device);

    // Auto-probe connected device hardware & query Metri Publish catalog on first visit
    if is_connected && !app.experimental_auto_probed && !app.is_busy() {
        app.experimental_auto_probed = true;
        app.trigger_experimental_probe();
    }

    let mut trigger_probe = false;
    let mut trigger_copy_spec = false;
    let mut copy_codename: Option<String> = None;
    let mut trigger_rom_lookup: Option<(
        String,
        String,
        String,
        Option<ExperimentalDeviceProfile>,
    )> = None;

    ScrollArea::vertical()
        .id_salt("experimental_view_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. HEADER BAR
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    section_kicker(
                        ui,
                        &c,
                        "EXPERIMENTAL",
                        tr(
                            lang,
                            "Hardware Probe & Katalog Custom ROM (Metri Publish)",
                            "Hardware Probe & Custom ROM Catalog (Metri Publish)",
                        ),
                        c.amber,
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::Flask, 28.0, c.amber, c.amber_bg, true);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "SoC, Kernel, Android & Custom ROM Explorer",
                                "SoC, Kernel, Android & Custom ROM Explorer",
                            ))
                            .size(19.5)
                            .strong()
                            .color(c.text),
                        );
                        badge(ui, "DEV ONLY", c.amber, c.amber_bg);
                        badge(ui, "READ-ONLY LAB", c.blue, c.blue_bg);
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let busy = app.is_busy();
                    if is_connected
                        && primary_button(
                            ui,
                            &c,
                            if busy {
                                tr(lang, "Memindai...", "Scanning...")
                            } else {
                                tr(lang, "Scan Ulang Hardware", "Rescan Hardware")
                            },
                            !busy,
                            c.accent_btn,
                        )
                        .clicked()
                    {
                        trigger_probe = true;
                    }
                    if app.experimental_profile.is_some()
                        && ui
                            .button(tr(lang, "Salin Spec (.md)", "Copy Spec (.md)"))
                            .on_hover_text(tr(
                                lang,
                                "Salin spesifikasi SoC, Kernel, Android & daftar repo ROM dalam format Markdown",
                                "Copy SoC, Kernel, Android & published ROM repos in Markdown format",
                            ))
                            .clicked()
                    {
                        trigger_copy_spec = true;
                    }
                });
            });

            ui.add_space(12.0);

            // 2. HARDWARE SPEC SECTION (SoC | Kernel Version | Android Version + Readiness)
            if let Some(profile) = app.experimental_profile.clone() {
                render_hardware_hero_cards(ui, &c, lang, &profile);
                ui.add_space(10.0);
                render_rom_readiness_card(ui, &c, lang, &profile, &mut copy_codename);
            } else if is_connected {
                card_frame(&c).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Membaca properti SoC, versi Kernel, Android, Treble & Bootloader via ADB...",
                                "Reading SoC, Kernel version, Android, Treble & Bootloader properties via ADB...",
                            ))
                            .size(13.0)
                            .color(c.text_secondary),
                        );
                    });
                });
            } else {
                Frame::new()
                    .fill(c.bg_card)
                    .stroke(Stroke::new(1.0, c.border_strong))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            tool_icon(
                                ui,
                                ToolIconKind::Smartphone,
                                38.0,
                                c.amber,
                                c.amber_bg,
                                false,
                            );
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Belum ada perangkat ADB terhubung (Mode Standby)",
                                        "No ADB device connected yet (Standby Mode)",
                                    ))
                                    .size(14.0)
                                    .strong()
                                    .color(c.text),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "Colok HP via USB/Wi-Fi ADB untuk membaca SoC, Kernel Version (GKI), Android Version, partisi A/B, & Bootloader secara otomatis — atau cek katalog Custom ROM terverifikasi dari Metri Publish berdasarkan codename di bawah.",
                                        "Connect your phone via USB/Wi-Fi ADB to automatically read SoC, Kernel Version (GKI), Android Version, A/B partitions & Bootloader — or query Metri's curated Custom ROM catalog by codename below.",
                                    ))
                                    .size(12.0)
                                    .color(c.text_secondary),
                                );
                            });
                        });
                    });
            }

            ui.add_space(14.0);

            // 3. METRI PUBLISH CUSTOM ROM & RECOVERY CATALOG LOOKUP
            render_repo_lookup_bar(app, ui, &c, lang, &mut trigger_rom_lookup);

            ui.add_space(10.0);

            if app.experimental_rom_checking {
                card_frame(&c).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{} `{}`...",
                                tr(
                                    lang,
                                    "Mengambil katalog Custom ROM & Recovery terpublikasi dari Metri untuk",
                                    "Fetching published Custom ROM & Recovery catalog from Metri for"
                                ),
                                app.experimental_codename_input.trim()
                            ))
                            .size(12.5)
                            .color(c.accent),
                        );
                    });
                });
            } else if let Some(report) = app.experimental_rom_report.clone() {
                render_rom_report_section(app, ui, &c, lang, &report);
            } else {
                subtle_card_frame(&c).show(ui, |ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Masukkan codename perangkat (contoh: `fogos`, `marble`, `panther`, `sweet`, `dizi`) atau sambungkan HP via ADB untuk melihat Custom ROM & Recovery yang sudah dipublikasikan di Metri.",
                            "Enter a device codename (e.g. `fogos`, `marble`, `panther`, `sweet`, `dizi`) or connect a phone via ADB to inspect published Custom ROMs & Recoveries from Metri.",
                        ))
                        .size(12.0)
                        .color(c.muted),
                    );
                });
            }

            ui.add_space(14.0);

            // 4. COMPACT READ-ONLY DISCLAIMER
            Frame::new()
                .fill(c.bg_card_alt)
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, "INFO", c.blue, c.blue_bg);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Menu Experimental bersifat 100% read-only: spesifikasi hardware dibaca lokal lewat ADB dan daftar Custom ROM diambil terpusat dari Metri Publish (/api/v1/android/*). ColkeApp tidak membuka bootloader atau melakukan flash ROM.",
                                "Experimental mode is 100% read-only: hardware specs are read locally over ADB and Custom ROM listings come centrally from Metri Publish (/api/v1/android/*). ColkeApp does not unlock bootloaders or flash ROMs.",
                            ))
                            .size(11.3)
                            .color(c.muted),
                        );
                    });
                });

            ui.add_space(12.0);
        });

    if trigger_probe {
        app.trigger_experimental_probe();
    }
    if trigger_copy_spec && let Some(prof) = &app.experimental_profile {
        let md = prof.markdown_summary(app.experimental_rom_report.as_ref());
        ui.ctx().copy_text(md);
        app.toast = Some((
            tr(
                lang,
                "Spesifikasi hardware & daftar repo Custom ROM disalin (.md)!",
                "Hardware spec & Custom ROM repo list copied (.md)!",
            )
            .into(),
            c.green,
        ));
    }
    if let Some(code) = copy_codename {
        ui.ctx().copy_text(code.clone());
        app.toast = Some((
            format!(
                "{}: `{code}`",
                tr(lang, "Codename disalin", "Codename copied")
            ),
            c.green,
        ));
    }
    if let Some((codename, brand, model, prof)) = trigger_rom_lookup {
        app.trigger_experimental_rom_check(codename, brand, model, prof);
    }
}

fn render_hardware_hero_cards(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    p: &ExperimentalDeviceProfile,
) {
    let (gki_fg, gki_bg) = match &p.gki_status {
        GkiStatus::Gki2 { .. } => (c.green, c.green_bg),
        GkiStatus::Gki1 { .. } => (c.blue, c.blue_bg),
        GkiStatus::NonGki => (c.amber, c.amber_bg),
    };

    ui.columns(3, |cols| {
        // Card 1: SoC (System-on-Chip)
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_height(126.0);
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Memory, 34.0, c.accent, c.blue_bg, true);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("SoC (SYSTEM-ON-CHIP)")
                            .size(10.5)
                            .strong()
                            .color(c.muted),
                    );
                    let abi_text = if p.cpu_abilist.is_empty() {
                        p.cpu_abi.clone()
                    } else if p.cpu_abilist.contains("armeabi-v7a") {
                        format!("{} (64+32-bit)", p.cpu_abi)
                    } else {
                        format!("{} (64-bit only)", p.cpu_abi)
                    };
                    badge(ui, &abi_text, c.blue, c.blue_bg);
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(&p.soc_marketing_name)
                    .size(15.5)
                    .strong()
                    .color(c.text),
            );
            ui.add_space(4.0);
            let model_str = if p.soc_model.is_empty() {
                "—"
            } else {
                &p.soc_model
            };
            let plat_str = if p.board_platform.is_empty() {
                "—"
            } else {
                &p.board_platform
            };
            ui.label(
                RichText::new(format!(
                    "Model: {model_str} • Platform: {plat_str} • {} Cores",
                    p.cpu_cores
                ))
                .monospace()
                .size(10.8)
                .color(c.text_secondary),
            );
            if !p.hardware_name.is_empty() && p.hardware_name != p.board_platform {
                ui.label(
                    RichText::new(format!("Hardware: {}", p.hardware_name))
                        .size(10.8)
                        .color(c.muted),
                );
            }
        });

        // Card 2: Kernel Version
        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_height(126.0);
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Bolt, 34.0, gki_fg, gki_bg, true);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("KERNEL VERSION")
                            .size(10.5)
                            .strong()
                            .color(c.muted),
                    );
                    badge(ui, &p.gki_status.badge_label(), gki_fg, gki_bg);
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Linux {}", p.kernel_short))
                    .size(15.5)
                    .strong()
                    .color(c.text),
            );
            ui.add_space(4.0);
            let rel_resp = ui.label(
                RichText::new(&p.kernel_release)
                    .monospace()
                    .size(10.8)
                    .color(c.text_secondary),
            );
            if !p.kernel_full.is_empty() {
                rel_resp.on_hover_text(&p.kernel_full);
            }
            if !p.kernel_compiler.is_empty() {
                ui.label(
                    RichText::new(format!("Compiler: {}", p.kernel_compiler))
                        .size(10.8)
                        .color(c.muted),
                );
            } else if p.gki_status.is_gki2() {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Mendukung modul GKI 2.0 (ramah GSI/KernelSU)",
                        "Supports GKI 2.0 generic kernel (GSI/KernelSU friendly)",
                    ))
                    .size(10.8)
                    .color(c.muted),
                );
            }
        });

        // Card 3: Android Version
        card_frame(c).show(&mut cols[2], |ui| {
            ui.set_min_height(126.0);
            ui.set_width(ui.available_width());
            let (tr_lbl, tr_fg, tr_bg) = if p.treble_enabled {
                let lbl = if p.vndk_version.is_empty() {
                    "Treble OK".to_string()
                } else {
                    format!("Treble • VNDK {}", p.vndk_version)
                };
                (lbl, c.green, c.green_bg)
            } else {
                ("No Treble".to_string(), c.amber, c.amber_bg)
            };
            ui.horizontal(|ui| {
                tool_icon(
                    ui,
                    ToolIconKind::Smartphone,
                    34.0,
                    c.green,
                    c.green_bg,
                    true,
                );
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("ANDROID VERSION")
                            .size(10.5)
                            .strong()
                            .color(c.muted),
                    );
                    badge(ui, &tr_lbl, tr_fg, tr_bg);
                });
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Android {} (API {})", p.android_version, p.sdk_int))
                    .size(15.5)
                    .strong()
                    .color(c.text),
            );
            ui.add_space(4.0);
            let patch = if p.security_patch.is_empty() {
                "—"
            } else {
                &p.security_patch
            };
            ui.label(
                RichText::new(format!("Patch: {patch} • First API: {}", p.first_api_level))
                    .monospace()
                    .size(10.8)
                    .color(c.text_secondary),
            );
            ui.label(
                RichText::new(format!(
                    "{} • {}: {}",
                    p.os_display,
                    tr(lang, "Codename", "Codename"),
                    p.codename
                ))
                .size(10.8)
                .color(c.muted),
            );
        });
    });
}

fn render_rom_readiness_card(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    p: &ExperimentalDeviceProfile,
    copy_codename: &mut Option<String>,
) {
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Kesiapan Partisi, Treble GSI & Bootloader",
                    "Partition, Treble GSI & Bootloader Readiness",
                ))
                .size(13.0)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if p.oem_unlock_supported {
                    badge(
                        ui,
                        tr(lang, "OEM Unlock Flag: Ada", "OEM Unlock Flag: Yes"),
                        c.blue,
                        c.blue_bg,
                    );
                }
                if !p.crypto_state.is_empty() {
                    badge(
                        ui,
                        &format!("Crypto: {}", p.crypto_state),
                        c.text_secondary,
                        c.bg_card_alt,
                    );
                }
            });
        });

        ui.add_space(8.0);

        ui.columns(4, |cols| {
            subtle_card_frame(c).show(&mut cols[0], |ui| {
                ui.set_min_height(56.0);
                ui.label(
                    RichText::new("DEVICE CODENAME")
                        .size(10.0)
                        .strong()
                        .color(c.muted),
                );
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if p.codename.is_empty() {
                            "—"
                        } else {
                            &p.codename
                        })
                        .monospace()
                        .size(13.5)
                        .strong()
                        .color(c.accent),
                    );
                    if !p.codename.is_empty()
                        && ui.small_button(tr(lang, "Salin", "Copy")).clicked()
                    {
                        *copy_codename = Some(p.codename.clone());
                    }
                });
            });

            subtle_card_frame(c).show(&mut cols[1], |ui| {
                ui.set_min_height(56.0);
                ui.label(
                    RichText::new(tr(lang, "SKEMA PARTISI", "PARTITION LAYOUT"))
                        .size(10.0)
                        .strong()
                        .color(c.muted),
                );
                ui.add_space(3.0);
                ui.label(
                    RichText::new(p.partition_summary())
                        .size(12.2)
                        .strong()
                        .color(c.text),
                );
            });

            subtle_card_frame(c).show(&mut cols[2], |ui| {
                ui.set_min_height(56.0);
                ui.label(
                    RichText::new("TREBLE GSI TARGET")
                        .size(10.0)
                        .strong()
                        .color(c.muted),
                );
                ui.add_space(3.0);
                ui.label(
                    RichText::new(&p.gsi_target_flavor)
                        .monospace()
                        .size(12.2)
                        .strong()
                        .color(if p.treble_enabled { c.green } else { c.amber }),
                );
            });

            subtle_card_frame(c).show(&mut cols[3], |ui| {
                ui.set_min_height(56.0);
                ui.label(
                    RichText::new("BOOTLOADER STATUS")
                        .size(10.0)
                        .strong()
                        .color(c.muted),
                );
                ui.add_space(3.0);
                let (bl_fg, bl_bg) = if p.is_bootloader_unlocked() {
                    (c.green, c.green_bg)
                } else {
                    (c.amber, c.amber_bg)
                };
                badge(ui, p.bootloader_label(lang), bl_fg, bl_bg);
            });
        });

        ui.add_space(8.0);
        Frame::new()
            .fill(c.blue_bg)
            .stroke(Stroke::new(1.0, c.border_strong))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} ({}):",
                            tr(lang, "Catatan OEM Unlock", "OEM Unlock Note"),
                            p.os_flavor.label()
                        ))
                        .size(11.5)
                        .strong()
                        .color(c.accent),
                    );
                    ui.label(
                        RichText::new(oem_bootloader_guidance(p.os_flavor, lang))
                            .size(11.5)
                            .color(c.text_secondary),
                    );
                });
            });
    });
}

fn render_repo_lookup_bar(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    trigger_rom_lookup: &mut Option<(String, String, String, Option<ExperimentalDeviceProfile>)>,
) {
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Katalog Custom ROM & Recovery Terkurasi (via Metri Publish)",
                    "Curated Custom ROM & Recovery Catalog (via Metri Publish)",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge(ui, "METRI PUBLISH API", c.green, c.green_bg);
            });
        });
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Codename:")
                    .size(12.0)
                    .strong()
                    .color(c.text_secondary),
            );
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.experimental_codename_input)
                    .desired_width(240.0)
                    .hint_text("e.g. fogos, marble, panther, dizi"),
            );
            let enter_pressed = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clean_code = app.experimental_codename_input.trim().to_string();
            let can_check = !app.experimental_rom_checking && !clean_code.is_empty();

            if primary_button(
                ui,
                c,
                if app.experimental_rom_checking {
                    tr(lang, "Memuat...", "Loading...")
                } else {
                    tr(lang, "Cek Katalog Metri", "Check Metri Catalog")
                },
                can_check,
                c.accent_btn,
            )
            .clicked()
                || (enter_pressed && can_check)
            {
                let matched_prof = app
                    .experimental_profile
                    .as_ref()
                    .filter(|p| p.codename.eq_ignore_ascii_case(&clean_code))
                    .cloned();
                let (brand, model) = matched_prof
                    .as_ref()
                    .map(|p| (p.brand.clone(), p.model.clone()))
                    .unwrap_or_default();
                *trigger_rom_lookup = Some((clean_code, brand, model, matched_prof));
            }

            if let Some(prof) = app.experimental_profile.clone()
                && !prof.codename.is_empty()
                && !app
                    .experimental_codename_input
                    .trim()
                    .eq_ignore_ascii_case(&prof.codename)
                && ui
                    .button(format!(
                        "{} (`{}`)",
                        tr(lang, "Pakai Perangkat Terhubung", "Use Connected Device"),
                        prof.codename
                    ))
                    .clicked()
            {
                app.experimental_codename_input = prof.codename.clone();
                *trigger_rom_lookup = Some((
                    prof.codename.clone(),
                    prof.brand.clone(),
                    prof.model.clone(),
                    Some(prof),
                ));
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "Contoh cepat:", "Quick samples:"))
                    .size(11.0)
                    .color(c.muted),
            );
            for (code, label, brand, model) in [
                ("fogos", "fogos (Moto G34/G45)", "Motorola", "moto g45 5G"),
                ("marble", "marble (POCO F5)", "Xiaomi", "POCO F5"),
                ("panther", "panther (Pixel 7)", "Google", "Pixel 7"),
                (
                    "sweet",
                    "sweet (Redmi Note 10 Pro)",
                    "Xiaomi",
                    "Redmi Note 10 Pro",
                ),
                ("dizi", "dizi (Redmi Pad Pro)", "Redmi", "Redmi Pad Pro"),
            ] {
                if ui
                    .add_enabled(
                        !app.experimental_rom_checking,
                        egui::Button::new(RichText::new(label).size(10.8).color(c.text_secondary))
                            .fill(c.bg_card_alt)
                            .stroke(Stroke::new(1.0, c.border))
                            .corner_radius(CornerRadius::same(5)),
                    )
                    .clicked()
                {
                    app.experimental_codename_input = code.to_string();
                    let matched_prof = app
                        .experimental_profile
                        .as_ref()
                        .filter(|p| p.codename.eq_ignore_ascii_case(code))
                        .cloned();
                    *trigger_rom_lookup = Some((
                        code.to_string(),
                        brand.to_string(),
                        model.to_string(),
                        matched_prof,
                    ));
                }
            }
        });
    });
}

fn render_rom_report_section(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    report: &CustomRomReport,
) {
    if let Some(err) = &report.error_message {
        Frame::new()
            .fill(c.red_bg)
            .stroke(Stroke::new(1.0, c.red_border))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge(ui, "METRI CATALOG", c.red, c.bg_card);
                    ui.label(RichText::new(err).size(12.2).color(c.red).strong());
                });
            });
        ui.add_space(8.0);
    }

    let official_roms = report.official_rom_count();
    let archive_roms = report.archive_rom_count();
    let official_rec = report.official_recovery_count();
    let verified_n = report.verified_count();
    let gsi_ok = report.entries.iter().any(|e| {
        e.category == RomCategory::TrebleGsi && e.status == RomSupportStatus::GsiCompatible
    });

    // Summary KPI strip
    let device_suffix = format!("{} {}", report.brand.trim(), report.model.trim())
        .trim()
        .to_string();
    let heading_text = if device_suffix.is_empty() {
        format!(
            "{} `{}`",
            tr(
                lang,
                "Katalog Publish Metri untuk",
                "Metri Published Catalog for"
            ),
            report.codename
        )
    } else {
        format!(
            "{} {} (`{}`)",
            tr(
                lang,
                "Katalog Publish Metri untuk",
                "Metri Published Catalog for"
            ),
            device_suffix,
            report.codename
        )
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(heading_text)
                .size(14.5)
                .strong()
                .color(c.text),
        );
        ui.label(
            RichText::new(format!(
                "({} {} • {})",
                tr(lang, "dicek", "checked"),
                report.checked_at,
                report.source_label
            ))
            .size(11.0)
            .color(c.muted),
        );

        ui.add_space(4.0);
        if report.total_repos > 0 {
            let sync_note = if report.last_global_sync_at.is_empty() {
                format!("{}/{} REPO ONLINE", report.online_repos, report.total_repos)
            } else {
                format!(
                    "{}/{} REPO ONLINE • Sync {}",
                    report.online_repos, report.total_repos, report.last_global_sync_at
                )
            };
            badge(
                ui,
                &sync_note,
                if report.online_repos > 0 {
                    c.green
                } else {
                    c.amber
                },
                if report.online_repos > 0 {
                    c.green_bg
                } else {
                    c.amber_bg
                },
            );
        }
        badge(
            ui,
            &format!("{official_roms} ROM"),
            if official_roms > 0 { c.green } else { c.muted },
            if official_roms > 0 {
                c.green_bg
            } else {
                c.bg_card_alt
            },
        );
        if archive_roms > 0 {
            badge(ui, &format!("{archive_roms} ARCHIVE"), c.amber, c.amber_bg);
        }
        badge(
            ui,
            &format!("{official_rec} RECOVERY"),
            if official_rec > 0 { c.blue } else { c.muted },
            if official_rec > 0 {
                c.blue_bg
            } else {
                c.bg_card_alt
            },
        );
        if verified_n > 0 {
            badge(ui, &format!("{verified_n} VERIFIED"), c.green, c.green_bg);
        }
        if gsi_ok {
            badge(ui, "TREBLE GSI OK", c.blue, c.blue_bg);
        }
    });

    if app.experimental_profile.is_none() && !report.oem_unlock_guidance.is_empty() {
        ui.add_space(6.0);
        Frame::new()
            .fill(c.blue_bg)
            .stroke(Stroke::new(1.0, c.border_strong))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("OEM Unlock: {}", report.oem_unlock_guidance))
                        .size(11.3)
                        .color(c.text_secondary),
                );
            });
    }

    ui.add_space(8.0);

    // Filter tabs
    let total_n = report.entries.len();
    let supported_n = report
        .entries
        .iter()
        .filter(|e| {
            matches!(
                e.status,
                RomSupportStatus::Official
                    | RomSupportStatus::GsiCompatible
                    | RomSupportStatus::Unofficial
            )
        })
        .count();
    let rom_n = report
        .entries
        .iter()
        .filter(|e| matches!(e.category, RomCategory::CustomRom | RomCategory::PrivacyOs))
        .count();
    let rec_gsi_n = report
        .entries
        .iter()
        .filter(|e| {
            matches!(
                e.category,
                RomCategory::Recovery | RomCategory::TrebleGsi | RomCategory::Kernel
            )
        })
        .count();

    ui.horizontal_wrapped(|ui| {
        filter_pill(
            ui,
            c,
            &mut app.experimental_rom_filter,
            ExperimentalRomFilter::All,
            &format!("{} ({total_n})", tr(lang, "Semua", "All")),
        );
        filter_pill(
            ui,
            c,
            &mut app.experimental_rom_filter,
            ExperimentalRomFilter::SupportedOnly,
            &format!(
                "{} ({supported_n})",
                tr(lang, "Aktif / Didukung", "Active / Supported")
            ),
        );
        filter_pill(
            ui,
            c,
            &mut app.experimental_rom_filter,
            ExperimentalRomFilter::CustomRomsOnly,
            &format!("Custom & Privacy ROM ({rom_n})"),
        );
        filter_pill(
            ui,
            c,
            &mut app.experimental_rom_filter,
            ExperimentalRomFilter::RecoveryAndGsi,
            &format!("Recovery & GSI ({rec_gsi_n})"),
        );
    });

    ui.add_space(8.0);

    let filtered: Vec<&RomRepoMatch> = report
        .entries
        .iter()
        .filter(|e| match app.experimental_rom_filter {
            ExperimentalRomFilter::All => true,
            ExperimentalRomFilter::SupportedOnly => matches!(
                e.status,
                RomSupportStatus::Official
                    | RomSupportStatus::GsiCompatible
                    | RomSupportStatus::Unofficial
            ),
            ExperimentalRomFilter::CustomRomsOnly => {
                matches!(e.category, RomCategory::CustomRom | RomCategory::PrivacyOs)
            }
            ExperimentalRomFilter::RecoveryAndGsi => matches!(
                e.category,
                RomCategory::Recovery | RomCategory::TrebleGsi | RomCategory::Kernel
            ),
        })
        .collect();

    if filtered.is_empty() && report.error_message.is_none() {
        subtle_card_frame(c).show(ui, |ui| {
            ui.label(
                RichText::new(if report.entries.is_empty() {
                    tr(
                        lang,
                        "Belum ada entri Custom ROM berstatus Published di Metri untuk codename ini. Pencarian Anda sudah dicatat di Metri agar Admin dapat mengurasi & mempublikasikan dukungan untuk perangkat ini.",
                        "No published Custom ROM entries exist in Metri for this codename yet. Your lookup has been recorded in Metri so admins can curate & publish support for this device.",
                    )
                } else {
                    tr(
                        lang,
                        "Tidak ada repo yang cocok dengan filter ini.",
                        "No repositories match this filter.",
                    )
                })
                .size(12.0)
                .color(c.muted),
            );
        });
    } else {
        for entry in filtered {
            render_repo_entry_card(ui, c, lang, entry);
            ui.add_space(6.0);
        }
    }

    ui.add_space(6.0);

    // Community & Source Discovery Card
    subtle_card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Cari Device Tree & Komunitas Unofficial:",
                    "Explore Unofficial Device Trees & Forums:",
                ))
                .size(12.0)
                .strong()
                .color(c.text),
            );
            ui.add_space(4.0);
            ui.hyperlink_to(
                RichText::new(format!("GitHub Device Trees (`{}`) ->", report.codename))
                    .size(12.0)
                    .strong()
                    .color(c.accent),
                &report.github_trees_url,
            );
            ui.label(RichText::new("•").color(c.muted));
            ui.hyperlink_to(
                RichText::new("XDA Developers Forum ->")
                    .size(12.0)
                    .strong()
                    .color(c.accent),
                &report.xda_search_url,
            );
            ui.label(RichText::new("•").color(c.muted));
            ui.hyperlink_to(
                RichText::new("PostmarketOS Wiki ->")
                    .size(12.0)
                    .strong()
                    .color(c.accent),
                &report.postmarket_url,
            );
        });
    });
}

fn render_repo_entry_card(ui: &mut Ui, c: &ThemeColors, lang: Language, item: &RomRepoMatch) {
    let (st_fg, st_bg, border_col) = match item.status {
        RomSupportStatus::Official => (c.green, c.green_bg, c.green_border),
        RomSupportStatus::GsiCompatible | RomSupportStatus::Unofficial => {
            (c.blue, c.blue_bg, c.border_strong)
        }
        RomSupportStatus::Unmaintained => (c.amber, c.amber_bg, c.amber_border),
        RomSupportStatus::Broken => (c.red, c.red_bg, c.red_border),
    };

    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, border_col))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(13, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                status_dot(ui, st_fg, 3.5);
                ui.label(
                    RichText::new(&item.distro_name)
                        .size(13.5)
                        .strong()
                        .color(c.text),
                );
                badge(
                    ui,
                    item.category.label(lang),
                    c.text_secondary,
                    c.bg_card_alt,
                );
                badge(ui, item.status.short_tag(), st_fg, st_bg);
                if item.is_verified {
                    badge(ui, "VERIFIED", c.green, c.green_bg);
                }
                if item.is_recommended {
                    badge(ui, "RECOMMENDED", c.accent, c.blue_bg);
                }
                if item.repo_health == "online" {
                    badge(ui, "REPO ONLINE", c.green, c.bg_card_alt);
                } else if item.repo_health == "degraded" {
                    badge(ui, "REPO DEGRADED", c.amber, c.amber_bg);
                } else if item.repo_health == "error" {
                    badge(ui, "REPO ERROR", c.red, c.red_bg);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !item.maintainer.is_empty() {
                        ui.label(
                            RichText::new(format!("by {}", item.maintainer))
                                .size(11.0)
                                .color(c.muted),
                        );
                    }
                    if !item.android_version.is_empty() {
                        badge(
                            ui,
                            &format!("Android {}", item.android_version),
                            c.text_secondary,
                            c.bg_card_alt,
                        );
                    }
                    if !item.latest_version.is_empty() && item.latest_version != "—" {
                        badge(ui, &item.latest_version, c.accent, c.blue_bg);
                    }
                });
            });

            if !item.summary.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(&item.summary)
                        .size(11.8)
                        .color(c.text_secondary),
                );
            }

            if !item.build_date.is_empty() || !item.min_kernel.is_empty() {
                ui.add_space(3.0);
                let mut meta_parts = Vec::new();
                if !item.build_date.is_empty() {
                    meta_parts.push(format!("Build: {}", item.build_date));
                }
                if !item.min_kernel.is_empty() {
                    meta_parts.push(format!("Kernel: {}", item.min_kernel));
                }
                ui.label(
                    RichText::new(meta_parts.join(" • "))
                        .monospace()
                        .size(10.5)
                        .color(c.muted),
                );
            }

            if !item.admin_notes.is_empty() {
                ui.add_space(5.0);
                Frame::new()
                    .fill(c.blue_bg)
                    .stroke(Stroke::new(1.0, c.border_strong))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(9, 5))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr(lang, "Catatan Kurasi Metri", "Metri Curated Note"),
                                item.admin_notes
                            ))
                            .size(11.2)
                            .color(c.text),
                        );
                    });
            }

            if !item.known_issues.is_empty() {
                ui.add_space(4.0);
                Frame::new()
                    .fill(c.amber_bg)
                    .stroke(Stroke::new(1.0, c.amber_border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(9, 5))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                tr(lang, "Peringatan / Known Issues", "Known Issues"),
                                item.known_issues
                            ))
                            .size(11.2)
                            .color(c.amber),
                        );
                    });
            }

            if !item.device_repos.is_empty() {
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Repo Tree:")
                            .size(10.8)
                            .strong()
                            .color(c.muted),
                    );
                    for repo in item.device_repos.iter().take(4) {
                        let url = if repo.starts_with("http://") || repo.starts_with("https://") {
                            repo.clone()
                        } else {
                            format!("https://github.com/LineageOS/{repo}")
                        };
                        let label = repo
                            .trim_end_matches('/')
                            .rsplit('/')
                            .next()
                            .unwrap_or(repo);
                        ui.hyperlink_to(
                            RichText::new(label).monospace().size(10.5).color(c.accent),
                            url,
                        );
                    }
                });
            }

            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                if !item.primary_url.is_empty() {
                    ui.hyperlink_to(
                        RichText::new(format!("{} ->", item.primary_label))
                            .size(11.5)
                            .strong()
                            .color(c.green),
                        &item.primary_url,
                    );
                }
                if let Some(guide_url) = &item.install_guide_url {
                    ui.label(RichText::new("•").color(c.muted));
                    ui.hyperlink_to(
                        RichText::new(tr(lang, "Panduan Install ->", "Install Guide ->"))
                            .size(11.5)
                            .color(c.accent),
                        guide_url,
                    );
                }
                if let Some(repo_url) = &item.repo_url {
                    ui.label(RichText::new("•").color(c.muted));
                    ui.hyperlink_to(
                        RichText::new(tr(lang, "Repositori Source ->", "Source Repo ->"))
                            .size(11.5)
                            .color(c.text_secondary),
                        repo_url,
                    );
                }
                if let Some(forum_url) = &item.forum_url {
                    ui.label(RichText::new("•").color(c.muted));
                    ui.hyperlink_to(
                        RichText::new("Wiki / Forum ->")
                            .size(11.5)
                            .color(c.text_secondary),
                        forum_url,
                    );
                }
            });
        });
}

fn filter_pill(
    ui: &mut Ui,
    c: &ThemeColors,
    current: &mut ExperimentalRomFilter,
    target: ExperimentalRomFilter,
    label: &str,
) {
    let active = *current == target;
    let resp = ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(if active {
            Color32::from_rgb(245, 251, 248)
        } else {
            c.text_secondary
        }))
        .fill(if active { c.accent_btn } else { c.bg_card_alt })
        .stroke(Stroke::new(1.0, if active { c.accent } else { c.border }))
        .corner_radius(CornerRadius::same(6)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *current = target;
    }
}
