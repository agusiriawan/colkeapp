use crate::adb::reveal_in_file_manager;
use crate::app::{ColkeApp, StbStudioStep};
use crate::i18n::{Language, tr};
use crate::models::{AdbConnectionState, format_bytes};
use crate::stb_flasher::{
    self, RemovableDisk, StbDeviceProfile, StbServerStack, pick_local_stb_image_file,
};
use crate::stb_ssh::{self, StbLiveTelemetry};
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, primary_button, section_kicker, status_dot,
    subtle_card_frame, tool_icon,
};
use egui::{Color32, CornerRadius, Frame, Margin, ProgressBar, RichText, ScrollArea, Stroke, Ui};

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    // Auto-load Metri STB catalog & removable disks on first visit
    if !app.stb_catalog_auto_loaded && !app.stb_catalog_loading {
        app.stb_catalog_auto_loaded = true;
        app.trigger_stb_catalog_refresh();
        app.trigger_stb_refresh_disks();
    }

    ScrollArea::vertical()
        .id_salt("stb_studio_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. HEADER
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    section_kicker(
                        ui,
                        &c,
                        "STB ARMBIAN SERVER",
                        tr(
                            lang,
                            "Armbian Linux Flasher, Auto-DTB & Server Provisioner (Metri Publish)",
                            "Armbian Linux Flasher, Auto-DTB & Server Provisioner (Metri Publish)",
                        ),
                        c.green,
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::Boxes, 28.0, c.green, c.green_bg, true);
                        ui.label(
                            RichText::new(tr(lang, "STB Armbian Server", "STB Armbian Server"))
                                .size(19.0)
                                .strong()
                                .color(c.text),
                        );
                        badge(ui, "HG680-P / B860H", c.green, c.green_bg);
                        if let Some(cat) = &app.stb_catalog {
                            if cat.using_fallback_presets {
                                badge(ui, "PRESET MODE", c.amber, c.amber_bg);
                            } else {
                                badge(
                                    ui,
                                    &format!(
                                        "METRI {} PUB · {}/{} REPO",
                                        cat.published_stb_count, cat.online_repos, cat.total_repos
                                    ),
                                    c.blue,
                                    c.blue_bg,
                                );
                            }
                        } else {
                            badge(ui, "METRI HUB", c.blue, c.blue_bg);
                        }
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            !app.stb_catalog_loading,
                            egui::Button::new(if app.stb_catalog_loading {
                                tr(lang, "Sinkronisasi...", "Syncing...")
                            } else {
                                tr(lang, "Segarkan Katalog Metri", "Refresh Metri Catalog")
                            }),
                        )
                        .clicked()
                    {
                        app.trigger_stb_catalog_refresh();
                    }
                });
            });

            ui.add_space(10.0);

            // 2. 4-STEP PIPELINE TAB BAR
            render_step_bar(app, ui, &c, lang);

            ui.add_space(12.0);

            // Notice banner if Metri catalog hasn't published STB entries yet (offline/fallback presets active)
            if let Some(notice) = app.stb_catalog.as_ref().and_then(|cat| cat.notice.clone()) {
                Frame::new()
                    .fill(c.amber_bg)
                    .stroke(Stroke::new(1.0, c.amber_border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            badge(ui, "METRI PUBLISH", c.amber, c.bg_card);
                            ui.label(RichText::new(notice).size(11.6).color(c.text));
                        });
                    });
                ui.add_space(10.0);
            }

            // 3. ACTIVE STEP CONTENT
            match app.stb_step {
                StbStudioStep::Catalog => render_step_catalog(app, ui, &c, lang),
                StbStudioStep::Flasher => render_step_flasher(app, ui, &c, lang),
                StbStudioStep::Multiboot => render_step_multiboot(app, ui, &c, lang),
                StbStudioStep::ServerSsh => render_step_server_ssh(app, ui, &c, lang),
            }
        });
}

fn render_step_bar(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let steps = [
        (
            StbStudioStep::Catalog,
            "1",
            tr(lang, "Katalog STB (Metri)", "STB Catalog (Metri)"),
            tr(lang, "HG680-P, B860H & Image", "HG680-P, B860H & Image"),
        ),
        (
            StbStudioStep::Flasher,
            "2",
            tr(lang, "Flash SD/USB + Auto-DTB", "Flash SD/USB + Auto-DTB"),
            tr(lang, "uEnv.txt & u-boot.ext", "uEnv.txt & u-boot.ext"),
        ),
        (
            StbStudioStep::Multiboot,
            "3",
            tr(lang, "Multiboot (ADB / Reset)", "Multiboot (ADB / Reset)"),
            tr(lang, "adb reboot update", "adb reboot update"),
        ),
        (
            StbStudioStep::ServerSsh,
            "4",
            tr(lang, "SSH eMMC & Panel Server", "SSH eMMC & Server Panel"),
            tr(
                lang,
                "eMMC, Cockpit, OMV, CasaOS",
                "eMMC, Cockpit, OMV, CasaOS",
            ),
        ),
    ];

    ui.columns(4, |cols| {
        for (idx, (step, num, title, sub)) in steps.into_iter().enumerate() {
            let active = app.stb_step == step;
            let fill = if active { c.green_bg } else { c.bg_card };
            let stroke = if active {
                Stroke::new(1.5, c.green)
            } else {
                Stroke::new(1.0, c.border)
            };
            let resp = Frame::new()
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(10, 8))
                .show(&mut cols[idx], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        badge(
                            ui,
                            num,
                            if active { c.btn_on_solid } else { c.text },
                            if active { c.accent_btn } else { c.bg_card_alt },
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(title).size(12.2).strong().color(if active {
                                c.green
                            } else {
                                c.text
                            }));
                            ui.label(RichText::new(sub).size(10.6).color(c.muted));
                        });
                    });
                })
                .response
                .interact(egui::Sense::click());
            if resp.clicked() {
                app.stb_step = step;
            }
        }
    });
}

// ============================================================================
// STEP 1: METRI STB CATALOG & IMAGE DOWNLOAD
// ============================================================================

fn render_step_catalog(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let mut select_profile: Option<StbDeviceProfile> = None;
    let mut download_profile: Option<StbDeviceProfile> = None;
    let mut pick_local_clicked = false;
    let mut go_next = false;

    // Search + Multi-OS filter bar
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "Cari STB / SoC / DTB:", "Search STB / SoC / DTB:"))
                    .size(12.5)
                    .strong()
                    .color(c.text),
            );
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_search_query)
                    .desired_width(210.0)
                    .hint_text("hg680p, b860h, s905x, x96..."),
            );
            for chip in [
                "hg680p",
                "b860h",
                "b860h-v5",
                "hg680-fj",
                "x96-mini",
                "x96-max-plus",
            ] {
                if ui.small_button(chip).clicked() {
                    app.stb_search_query = chip.to_string();
                }
            }
            if !app.stb_search_query.is_empty() && ui.small_button("Reset").clicked() {
                app.stb_search_query.clear();
            }
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "Pilihan OS / Distro:", "OS / Distro:"))
                    .size(12.0)
                    .strong()
                    .color(c.text_secondary),
            );
            for (code, label) in [
                ("", tr(lang, "Semua OS", "All OS")),
                ("bookworm", "Debian 12 (Bookworm)"),
                ("trixie", "Debian 13 (Trixie)"),
                ("noble", "Ubuntu 24.04 (Noble)"),
                ("casaos", "CasaOS (Armbian)"),
                ("openwrt", "OpenWrt (~340MB)"),
                ("immortalwrt", "ImmortalWrt (~358MB)"),
            ] {
                let active = app.stb_os_filter == code;
                if ui
                    .selectable_label(active, RichText::new(label).size(11.6))
                    .clicked()
                {
                    app.stb_os_filter = code.to_string();
                }
            }
        });
    });

    ui.add_space(10.0);

    if app.stb_catalog_loading && app.stb_catalog.is_none() {
        card_frame(c).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Memuat katalog STB Armbian terpublikasi dari Metri...",
                        "Loading published STB Armbian catalog from Metri...",
                    ))
                    .size(12.5)
                    .color(c.text_secondary),
                );
            });
        });
        return;
    }

    let devices: Vec<StbDeviceProfile> = app
        .stb_catalog
        .as_ref()
        .map(|cat| {
            cat.devices
                .iter()
                .filter(|d| {
                    d.matches_query(&app.stb_search_query)
                        && d.matches_os_filter(&app.stb_os_filter)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    // Selected Profile Hero Card
    if let Some(sel) = app.selected_stb_profile() {
        Frame::new()
            .fill(c.bg_card)
            .stroke(Stroke::new(1.5, c.green_border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("Target Aktif: {}", sel.display_title()))
                            .size(15.0)
                            .strong()
                            .color(c.text),
                    );
                    badge(ui, &sel.codename, c.blue, c.blue_bg);
                    badge(ui, &sel.soc, c.green, c.green_bg);
                    if sel.is_openwrt() {
                        badge(
                            ui,
                            &format!("{} · ULTRA LIGHT", sel.distro_label),
                            c.blue,
                            c.blue_bg,
                        );
                    } else if !sel.distro_label.is_empty() {
                        badge(ui, &sel.distro_label, c.green, c.green_bg);
                    }
                    if sel.from_metri {
                        badge(ui, "METRI PUBLISHED", c.green, c.green_bg);
                    } else {
                        badge(ui, "PRESET OFFLINE", c.amber, c.amber_bg);
                    }
                    if sel.is_verified {
                        badge(ui, "VERIFIED", c.green, c.green_bg);
                    }
                    if sel.is_recommended {
                        badge(ui, "RECOMMENDED", c.amber, c.amber_bg);
                    }
                });

                ui.add_space(6.0);
                ui.columns(3, |cols| {
                    subtle_card_frame(c).show(&mut cols[0], |ui| {
                        ui.label(
                            RichText::new("DEVICE TREE (DTB)")
                                .size(10.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.label(
                            RichText::new(if sel.dtb_file.is_empty() {
                                "-"
                            } else {
                                &sel.dtb_file
                            })
                            .monospace()
                            .size(11.6)
                            .color(c.text),
                        );
                        ui.label(
                            RichText::new(format!("Config: {}", sel.boot_conf))
                                .size(10.8)
                                .color(c.text_secondary),
                        );
                    });
                    subtle_card_frame(c).show(&mut cols[1], |ui| {
                        ui.label(
                            RichText::new("U-BOOT & eMMC ID")
                                .size(10.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} -> u-boot.ext",
                                if sel.uboot_overload.is_empty() {
                                    "-"
                                } else {
                                    &sel.uboot_overload
                                }
                            ))
                            .monospace()
                            .size(11.5)
                            .color(c.text),
                        );
                        ui.label(
                            RichText::new(format!(
                                "armbian-install ID: {} • {}",
                                if sel.armbian_install_id.is_empty() {
                                    "-"
                                } else {
                                    &sel.armbian_install_id
                                },
                                sel.distro_label
                            ))
                            .size(10.8)
                            .color(c.green),
                        );
                    });
                    subtle_card_frame(c).show(&mut cols[2], |ui| {
                        ui.label(
                            RichText::new("SPESIFIKASI & IMAGE")
                                .size(10.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.label(
                            RichText::new(if sel.specs.is_empty() {
                                "-"
                            } else {
                                &sel.specs
                            })
                            .size(11.5)
                            .strong()
                            .color(c.text),
                        );
                        let sz = if sel.image_size_bytes > 0 {
                            format!(
                                "{} • {}",
                                format_bytes(sel.image_size_bytes),
                                if sel.build_date.is_empty() {
                                    &sel.latest_version
                                } else {
                                    &sel.build_date
                                }
                            )
                        } else {
                            sel.latest_version.clone()
                        };
                        ui.label(RichText::new(sz).size(10.8).color(c.text_secondary));
                    });
                });

                if !sel.summary.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(&sel.summary)
                            .size(11.6)
                            .color(c.text_secondary),
                    );
                }

                if !sel.admin_notes.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Catatan Admin: {}", sel.admin_notes))
                            .size(11.5)
                            .color(c.blue),
                    );
                }
                if !sel.known_issues.is_empty() {
                    ui.label(
                        RichText::new(format!("Perhatian: {}", sel.known_issues))
                            .size(11.5)
                            .color(c.amber),
                    );
                }

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if !sel.download_url.is_empty()
                        && primary_button(
                            ui,
                            c,
                            if app.stb_flash_busy {
                                tr(lang, "Mengunduh...", "Downloading...")
                            } else {
                                tr(
                                    lang,
                                    "Unduh Image Armbian (.img.gz)",
                                    "Download Armbian Image (.img.gz)",
                                )
                            },
                            !app.stb_flash_busy,
                            c.accent_btn,
                        )
                        .clicked()
                    {
                        download_profile = Some(sel.clone());
                    }
                    if ui
                        .add_enabled(
                            !app.stb_flash_busy,
                            egui::Button::new(tr(
                                lang,
                                "Pilih File Image Lokal (.img / .img.gz)",
                                "Pick Local Image (.img / .img.gz)",
                            )),
                        )
                        .clicked()
                    {
                        pick_local_clicked = true;
                    }
                    if ui
                        .button(tr(
                            lang,
                            "Lanjut ke Step 2: Flash SD/USB ->",
                            "Continue to Step 2: Flash SD/USB ->",
                        ))
                        .clicked()
                    {
                        go_next = true;
                    }
                });

                if !app.stb_local_image_path.trim().is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Image aktif: {}", app.stb_local_image_path))
                            .monospace()
                            .size(11.2)
                            .color(c.green),
                    );
                }
                if let Some(ref prog) = app.stb_flash_progress {
                    ui.add_space(6.0);
                    ui.add(
                        ProgressBar::new(prog.percent)
                            .text(format!("{} — {}", prog.stage, prog.detail))
                            .animate(true),
                    );
                }
            });
        ui.add_space(10.0);
    }

    // List of STB profiles
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} ({})",
                    tr(
                        lang,
                        "Daftar Profil STB Armbian",
                        "Available STB Armbian Profiles"
                    ),
                    devices.len()
                ))
                .size(13.5)
                .strong()
                .color(c.text),
            );
        });
        ui.add_space(6.0);

        for dev in &devices {
            let is_selected = dev.selection_key() == app.stb_selected_key;
            let fill = if is_selected {
                c.green_bg
            } else {
                c.bg_card_alt
            };
            let stroke = if is_selected {
                Stroke::new(1.3, c.green)
            } else {
                Stroke::new(1.0, c.border)
            };
            Frame::new()
                .fill(fill)
                .stroke(stroke)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(dev.display_title())
                                        .size(13.0)
                                        .strong()
                                        .color(c.text),
                                );
                                badge(ui, &dev.soc, c.blue, c.blue_bg);
                                if !dev.armbian_install_id.is_empty() {
                                    badge(
                                        ui,
                                        &format!("ID {}", dev.armbian_install_id),
                                        c.amber,
                                        c.amber_bg,
                                    );
                                }
                                if dev.is_verified {
                                    badge(ui, "VERIFIED", c.green, c.green_bg);
                                }
                                if !dev.distro_label.is_empty() {
                                    let (dfg, dbg) = if dev.is_openwrt() {
                                        (c.blue, c.blue_bg)
                                    } else {
                                        (c.text_secondary, c.bg_card)
                                    };
                                    badge(ui, &dev.distro_label, dfg, dbg);
                                }
                                if dev.is_openwrt() {
                                    badge(ui, "ULTRA LIGHT", c.green, c.green_bg);
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "DTB: {} • u-boot: {} • {}",
                                    dev.dtb_file, dev.uboot_overload, dev.specs
                                ))
                                .monospace()
                                .size(11.0)
                                .color(c.text_secondary),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if is_selected {
                                badge(ui, "DIPILIH", c.green, c.bg_card);
                            } else if ui.button(tr(lang, "Pilih", "Select")).clicked() {
                                select_profile = Some(dev.clone());
                            }
                        });
                    });
                });
            ui.add_space(5.0);
        }
    });

    if let Some(p) = select_profile {
        app.stb_selected_key = p.selection_key();
        if !p.armbian_install_id.is_empty() {
            app.stb_emmc_board_id_input = p.armbian_install_id.clone();
        }
        app.stb_ssh_config.username = p.default_ssh_user.clone();
    }
    if let Some(p) = download_profile {
        app.trigger_stb_download_image(p);
    }
    if pick_local_clicked && let Some(path) = pick_local_stb_image_file() {
        app.stb_local_image_path = path.to_string_lossy().to_string();
    }
    if go_next {
        app.stb_step = StbStudioStep::Flasher;
    }
}

// ============================================================================
// STEP 2: SAFE REMOVABLE SD/USB FLASHER + AUTO-DTB / U-BOOT PATCHER
// ============================================================================

fn render_step_flasher(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let Some(profile) = app.selected_stb_profile() else {
        subtle_card_frame(c).show(ui, |ui| {
            ui.label(
                RichText::new("Pilih profil STB terlebih dahulu di Step 1.")
                    .size(12.5)
                    .color(c.muted),
            );
        });
        return;
    };

    let mut trigger_refresh_disks = false;
    let mut trigger_pick_file = false;
    let mut trigger_dry_run = false;
    let mut trigger_real_flash: Option<RemovableDisk> = None;

    // 1. Source Image & Auto-Patch Config Card
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "1. Sumber Image & Auto-Patch Partisi BOOT",
                    "1. Source Image & Automatic BOOT Partition Patch",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            badge(ui, &profile.display_title(), c.green, c.green_bg);
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new("File Image:").size(12.0).color(c.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_local_image_path)
                    .desired_width(ui.available_width() - 120.0)
                    .hint_text("/path/to/Armbian_..._amlogic_s905x_bookworm_...img.gz"),
            );
            if ui
                .add_enabled(!app.stb_flash_busy, egui::Button::new("Browse..."))
                .clicked()
            {
                trigger_pick_file = true;
            }
        });

        ui.add_space(6.0);
        subtle_card_frame(c).show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "Konfigurasi Auto-Patch yang diterapkan otomatis ke partisi FAT32 BOOT setelah flash:",
                    "Auto-Patch applied automatically to the FAT32 BOOT partition right after flashing:",
                ))
                .size(11.6)
                .strong()
                .color(c.text),
            );
            ui.label(
                RichText::new(format!(
                    "• {}  ->  FDT={}\n• Bootloader  ->  salin {} menjadi u-boot.ext\n• Receipt  ->  colkeapp_stb_manifest.txt (armbian-install ID: {})",
                    profile.boot_conf,
                    profile.dtb_path,
                    profile.uboot_overload,
                    profile.armbian_install_id
                ))
                .monospace()
                .size(11.2)
                .color(c.green),
            );
            ui.add_space(4.0);
            ui.checkbox(
                &mut app.stb_write_casaos_helper,
                tr(
                    lang,
                    "Sertakan skrip `colkeapp-install-casaos.sh` di partisi BOOT (siap jalankan via console/SSH)",
                    "Include `colkeapp-install-casaos.sh` helper script on BOOT partition",
                ),
            );
        });
    });

    ui.add_space(10.0);

    // 2. Removable Disk Selection & Double-Safety Gate
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "2. Target MicroSD / USB Flashdisk (Disk OS Internal Diblokir 100%)",
                    "2. Target MicroSD / USB Drive (Internal OS Disks Strictly Blocked)",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !app.stb_disks_loading && !app.stb_flash_busy,
                        egui::Button::new(if app.stb_disks_loading {
                            tr(lang, "Memindai Disk...", "Scanning Disks...")
                        } else {
                            tr(lang, "Refresh Disk SD/USB", "Refresh SD/USB Disks")
                        }),
                    )
                    .clicked()
                {
                    trigger_refresh_disks = true;
                }
            });
        });

        ui.add_space(6.0);
        if app.stb_disks.is_empty() {
            subtle_card_frame(c).show(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Belum ada MicroSD Card atau USB Flashdisk eksternal yang terdeteksi. Pasang SD Card Reader lalu klik 'Refresh Disk SD/USB' — atau klik 'Uji Dry-Run (Simulasi Auto-DTB)' di bawah untuk menguji alur Auto-DTB tanpa perangkat fisik.",
                        "No external MicroSD card or USB flash drive detected yet. Insert an SD card reader and click 'Refresh SD/USB Disks' — or use 'Dry-Run Simulation' below to test Auto-DTB patching without hardware.",
                    ))
                    .size(12.0)
                    .color(c.muted),
                );
            });
        } else {
            for disk in &app.stb_disks {
                let selected = disk.device_path == app.stb_selected_disk_path;
                let fill = if selected { c.amber_bg } else { c.bg_card_alt };
                let stroke = if selected {
                    Stroke::new(1.5, c.amber)
                } else {
                    Stroke::new(1.0, c.border)
                };
                Frame::new()
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .radio(selected, RichText::new(disk.label()).size(12.2).strong())
                                .clicked()
                            {
                                app.stb_selected_disk_path = disk.device_path.clone();
                                app.stb_confirm_disk_input.clear();
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    badge(ui, "REMOVABLE SAFE", c.green, c.green_bg);
                                },
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        }

        let active_disk = app
            .stb_disks
            .iter()
            .find(|d| d.device_path == app.stb_selected_disk_path)
            .cloned();

        ui.add_space(8.0);
        if let Some(ref disk) = active_disk {
            Frame::new()
                .fill(c.red_bg)
                .stroke(Stroke::new(1.0, c.red_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "KONFIRMASI KEAMANAN: Seluruh isi {} ({}) akan ditimpa total! Ketik persis `{}` untuk membuka tombol Flash:",
                            disk.device_path, disk.name, disk.confirm_token
                        ))
                        .size(11.8)
                        .strong()
                        .color(c.red),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut app.stb_confirm_disk_input)
                                .desired_width(180.0)
                                .hint_text(&disk.confirm_token),
                        );
                        let confirmed = app.stb_confirm_disk_input.trim() == disk.confirm_token;
                        let has_img = !app.stb_local_image_path.trim().is_empty();
                        if primary_button(
                            ui,
                            c,
                            tr(lang, "Flash SD/USB & Auto-DTB Sekarang", "Flash SD/USB & Auto-DTB Now"),
                            confirmed && has_img && !app.stb_flash_busy,
                            c.danger_btn,
                        )
                        .clicked()
                        {
                            trigger_real_flash = Some(disk.clone());
                        }
                    });
                });
            ui.add_space(8.0);
        }

        // Always-available Dry-Run Simulation Button (works without physical SD card!)
        ui.horizontal_wrapped(|ui| {
            if primary_button(
                ui,
                c,
                tr(
                    lang,
                    "Uji Dry-Run (Simulasi Auto-DTB & u-boot)",
                    "Run Dry-Run Simulation (Auto-DTB & u-boot)",
                ),
                !app.stb_flash_busy,
                c.accent_btn,
            )
            .clicked()
            {
                trigger_dry_run = true;
            }
            ui.label(
                RichText::new(tr(
                    lang,
                    "Aman 100%: membuat folder BOOT simulasi di cache lokal tanpa menyentuh disk apapun.",
                    "100% safe: creates a simulated BOOT folder in local cache without touching any disk.",
                ))
                .size(11.2)
                .color(c.muted),
            );
        });

        if let Some(ref prog) = app.stb_flash_progress {
            ui.add_space(8.0);
            ui.add(
                ProgressBar::new(prog.percent)
                    .text(format!("{} — {}", prog.stage, prog.detail))
                    .animate(true),
            );
        }
    });

    // 3. Flash Result Report Card
    if let Some(ref rep) = app.stb_last_flash_report {
        ui.add_space(10.0);
        Frame::new()
            .fill(c.green_bg)
            .stroke(Stroke::new(1.2, c.green_border))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        if rep.dry_run {
                            "DRY-RUN OK"
                        } else {
                            "FLASH SELESAI"
                        },
                        c.green,
                        c.bg_card,
                    );
                    ui.label(
                        RichText::new(&rep.target_desc)
                            .size(13.0)
                            .strong()
                            .color(c.text),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "• DTB Diterapkan: {}\n• u-boot.ext: {}\n• Ukuran Tulis: {} • Eject: {} • Helper CasaOS: {} • SHA-256: {}",
                        rep.dtb_patched.as_deref().unwrap_or("-"),
                        rep.uboot_patched.as_deref().unwrap_or("-"),
                        if rep.image_bytes_written > 0 {
                            format_bytes(rep.image_bytes_written)
                        } else {
                            "Simulasi".into()
                        },
                        if rep.ejected { "Aman (Ejected)" } else { "-" },
                        if rep.helper_script_written {
                            "Disertakan"
                        } else {
                            "Tidak"
                        },
                        &rep.image_sha256[..rep.image_sha256.len().min(20)]
                    ))
                    .monospace()
                    .size(11.2)
                    .color(c.text),
                );
                for note in &rep.notes {
                    ui.label(RichText::new(note).size(11.5).color(c.text_secondary));
                }
                if let Some(ref dir) = rep.boot_mount_path
                    && dir.exists()
                {
                    ui.add_space(4.0);
                    if ui
                        .button(tr(
                            lang,
                            "Buka Folder BOOT di Finder / Explorer",
                            "Reveal BOOT Folder in File Manager",
                        ))
                        .clicked()
                    {
                        reveal_in_file_manager(dir, false);
                    }
                }
            });
    }

    if trigger_refresh_disks {
        app.trigger_stb_refresh_disks();
    }
    if trigger_pick_file && let Some(path) = pick_local_stb_image_file() {
        app.stb_local_image_path = path.to_string_lossy().to_string();
    }
    if trigger_dry_run {
        app.trigger_stb_dry_run_flash(profile);
    } else if let Some(disk) = trigger_real_flash {
        app.trigger_stb_real_flash(profile, disk);
    }
}

// ============================================================================
// STEP 3: ADB MULTIBOOT TRIGGER (`adb reboot update`) & TOOTHPICK GUIDE
// ============================================================================

fn render_step_multiboot(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let is_adb_connected = app
        .active_device_info
        .as_ref()
        .is_some_and(|d| d.connection_state == AdbConnectionState::Device);

    let mut connect_adb_ip: Option<String> = None;
    let mut trigger_probe_hint = false;
    let mut trigger_reboot_update = false;

    card_frame(c).show(ui, |ui| {
        ui.label(
            RichText::new(tr(
                lang,
                "Pemicu Multiboot STB via ADB (Tanpa Tusuk Gigi)",
                "STB Multiboot Trigger via ADB (No Toothpick Needed)",
            ))
            .size(14.0)
            .strong()
            .color(c.text),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                lang,
                "Jika STB HG680-P / B860H Anda masih booting ke Android dan sudah unlock/root, sambungkan via ADB LAN (port 5555) atau USB, pasang MicroSD Armbian, lalu klik tombol di bawah untuk langsung memicu `adb reboot update`.",
                "If your HG680-P / B860H still boots Android and is unlocked/rooted, connect via ADB over LAN (port 5555) or USB, insert the Armbian MicroSD card, and click below to trigger `adb reboot update`.",
            ))
            .size(12.0)
            .color(c.text_secondary),
        );

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("ADB TCP/IP STB:").size(12.0).color(c.text));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_adb_ip_input)
                    .desired_width(190.0)
                    .hint_text("192.168.1.50:5555"),
            );
            if ui
                .add_enabled(
                    !app.is_busy() && !app.stb_adb_ip_input.trim().is_empty(),
                    egui::Button::new("ADB Connect"),
                )
                .clicked()
            {
                let mut addr = app.stb_adb_ip_input.trim().to_string();
                if !addr.contains(':') {
                    addr.push_str(":5555");
                }
                connect_adb_ip = Some(addr);
            }
            if is_adb_connected
                && ui
                    .button(tr(lang, "Deteksi Chipset Amlogic", "Detect Amlogic Chipset"))
                    .clicked()
            {
                trigger_probe_hint = true;
            }
        });

        ui.add_space(8.0);
        if is_adb_connected {
            let dev = app.active_device_info.as_ref().unwrap();
            subtle_card_frame(c).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    status_dot(ui, c.green, 5.0);
                    ui.label(
                        RichText::new(format!(
                            "ADB Aktif: {} {} ({})",
                            dev.brand, dev.model, dev.serial
                        ))
                        .size(12.4)
                        .strong()
                        .color(c.text),
                    );
                });
                if let Some(ref hint) = app.stb_adb_hint {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&hint.summary)
                            .size(11.6)
                            .color(if hint.is_likely_amlogic_stb {
                                c.green
                            } else {
                                c.amber
                            }),
                    );
                }
                ui.add_space(6.0);
                if primary_button(
                    ui,
                    c,
                    tr(
                        lang,
                        "Reboot STB ke Multiboot (adb reboot update)",
                        "Reboot STB to Multiboot (adb reboot update)",
                    ),
                    !app.is_busy(),
                    c.accent_btn,
                )
                .clicked()
                {
                    trigger_reboot_update = true;
                }
            });
        } else {
            subtle_card_frame(c).show(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Belum ada STB terhubung ke ADB. Masukkan IP STB (contoh: 192.168.1.50:5555) lalu klik ADB Connect, atau gunakan metode tombol reset di bawah.",
                        "No STB connected over ADB yet. Enter the STB IP (e.g. 192.168.1.50:5555) and click ADB Connect, or use the hardware reset method below.",
                    ))
                    .size(11.8)
                    .color(c.muted),
                );
            });
        }
    });

    ui.add_space(10.0);

    // Toothpick & Locked Stock Firmware Guide Card
    card_frame(c).show(ui, |ui| {
        ui.label(
            RichText::new(tr(
                lang,
                "Alternatif Tanpa ADB: Metode Tombol Reset (Tusuk Gigi) — HG680-P / B860H",
                "No-ADB Fallback: Hardware Reset Button (Toothpick Method) — HG680-P / B860H",
            ))
            .size(13.5)
            .strong()
            .color(c.text),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "1. Cabut adaptor daya STB HG680-P / B860H.\n\
                 2. Pasang MicroSD Armbian (hasil Step 2) + sambungkan kabel LAN RJ45 ke router.\n\
                 3. Tekan dan tahan tombol reset tersembunyi di lubang port AV (atau tombol power/reset pada B860H) menggunakan tusuk gigi.\n\
                 4. Sambil ditahan, colokkan adaptor daya. Tahan ~5–8 detik hingga logo boot berubah/muncul konsol Linux, lalu lepas.\n\
                 5. Tunggu 30–60 detik hingga Armbian mendapat IP dari router, lalu lanjut ke Step 4 (SSH eMMC & CasaOS)!",
            )
            .size(12.0)
            .color(c.text_secondary),
        );
        ui.add_space(6.0);
        Frame::new()
            .fill(c.amber_bg)
            .stroke(Stroke::new(1.0, c.amber_border))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "Catatan Firmware Indihome Stock: STB HG680-P / B860H bawaan pabrik yang masih terkunci (belum unlock/root) terkadang memblokir boot SD card sebelum bootloader multiboot diaktifkan.",
                    )
                    .size(11.3)
                    .color(c.text),
                );
            });
    });

    if let Some(addr) = connect_adb_ip {
        app.trigger_wireless_connect(addr);
    }
    if trigger_probe_hint {
        app.trigger_stb_adb_probe_hint();
    }
    if trigger_reboot_update {
        app.trigger_stb_adb_reboot_update();
    }
}

// ============================================================================
// STEP 4 (PHASE 2): LAN SCANNER + SSH LIVE TELEMETRY + eMMC + 1-CLICK CASAOS
// ============================================================================

fn render_step_server_ssh(app: &mut ColkeApp, ui: &mut Ui, c: &ThemeColors, lang: Language) {
    let profile = app.selected_stb_profile();
    let stacks: Vec<StbServerStack> = app
        .stb_catalog
        .as_ref()
        .map(|cat| cat.server_stacks.clone())
        .unwrap_or_else(stb_flasher::builtin_fallback_server_stacks);

    let mut trigger_scan_lan = false;
    let mut trigger_probe_ssh = false;
    let mut trigger_open_terminal = false;
    let mut trigger_apt_update = false;
    let mut trigger_emmc_install = false;
    let mut trigger_poweroff = false;
    let mut trigger_install_stack: Option<StbServerStack> = None;

    // 1. LAN Discovery + SSH Credentials Card
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "1. Temukan & Koneksi SSH ke STB Armbian di Jaringan LAN",
                    "1. Discover & Connect SSH to Armbian STB on LAN",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            badge(ui, "PHASE 2 · SSH", c.green, c.green_bg);
        });
        ui.add_space(6.0);

        // LAN Scanner row
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Subnet /24:").size(12.0).color(c.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_lan_subnet_input)
                    .desired_width(115.0)
                    .hint_text("192.168.1"),
            );
            if ui
                .add_enabled(
                    !app.stb_lan_scanning,
                    egui::Button::new(if app.stb_lan_scanning {
                        tr(lang, "Memindai Port 22...", "Scanning Port 22...")
                    } else {
                        tr(lang, "Scan STB di LAN (Port 22)", "Scan LAN for STB (Port 22)")
                    }),
                )
                .clicked()
            {
                trigger_scan_lan = true;
            }
            if !app.stb_lan_hosts.is_empty() {
                ui.label(
                    RichText::new(format!("Ditemukan {} host SSH:", app.stb_lan_hosts.len()))
                        .size(11.5)
                        .color(c.green),
                );
            }
        });

        if !app.stb_lan_hosts.is_empty() {
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                for host in &app.stb_lan_hosts {
                    let selected = app.stb_ssh_config.host.trim() == host.ip;
                    let label = format!("{} ({}ms)", host.ip, host.latency_ms);
                    if ui
                        .selectable_label(selected, RichText::new(label).monospace().size(11.5))
                        .on_hover_text(&host.banner)
                        .clicked()
                    {
                        app.stb_ssh_config.host = host.ip.clone();
                    }
                }
            });
        }

        ui.add_space(8.0);
        // SSH Form row
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("IP STB:").size(12.0).color(c.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_ssh_config.host)
                    .desired_width(135.0)
                    .hint_text("192.168.1.44"),
            );
            ui.label(RichText::new("User:").size(12.0).color(c.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_ssh_config.username)
                    .desired_width(75.0)
                    .hint_text("root"),
            );
            ui.label(RichText::new("Password:").size(12.0).color(c.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_ssh_config.password)
                    .password(true)
                    .desired_width(110.0)
                    .hint_text("1234"),
            );
            ui.label(RichText::new("SSH Key (opsional):").size(11.5).color(c.muted));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_ssh_config.key_path)
                    .desired_width(130.0)
                    .hint_text("~/.ssh/id_ed25519"),
            );
        });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button(
                ui,
                c,
                if app.stb_ssh_probing {
                    tr(lang, "Menghubungkan...", "Connecting...")
                } else {
                    tr(lang, "Konek & Baca Telemetry STB", "Connect & Read STB Telemetry")
                },
                !app.stb_ssh_probing && !app.stb_ssh_config.host.trim().is_empty(),
                c.accent_btn,
            )
            .clicked()
            {
                trigger_probe_ssh = true;
            }
            if ui
                .add_enabled(
                    !app.stb_ssh_config.host.trim().is_empty(),
                    egui::Button::new(tr(
                        lang,
                        "Buka Terminal SSH Interaktif",
                        "Open Interactive SSH Terminal",
                    )),
                )
                .on_hover_text(tr(
                    lang,
                    "Cocok untuk login pertama Armbian (ganti password root default 1234) atau menjalankan armbian-install secara manual",
                    "Ideal for first-boot Armbian login (changing default root password 1234) or interactive armbian-install",
                ))
                .clicked()
            {
                trigger_open_terminal = true;
            }
            ui.label(
                RichText::new(tr(
                    lang,
                    "Default Ophub Armbian pertama kali: user `root`, password `1234` (ganti lewat Terminal Interaktif jika diminta saat first-boot).",
                    "Default Ophub Armbian first boot: user `root`, password `1234` (use Interactive Terminal if prompted to set a new root password).",
                ))
                .size(11.0)
                .color(c.muted),
            );
        });
    });

    // 2. Live Armbian Telemetry Cards (when connected)
    if let Some(tel) = app.stb_ssh_telemetry.clone() {
        ui.add_space(10.0);
        render_live_telemetry_cards(ui, c, &tel);
    }

    ui.add_space(10.0);

    // 3. Guided eMMC Migration Card (`armbian-install`)
    card_frame(c).show(ui, |ui| {
        let rec_id = profile
            .as_ref()
            .map(|p| p.armbian_install_id.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("105");
        let rec_name = profile
            .as_ref()
            .map(|p| p.display_title())
            .unwrap_or_else(|| "HG680-P".into());

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "2. Pindahkan Armbian ke eMMC Internal (armbian-install)",
                    "2. Migrate Armbian to Internal eMMC (armbian-install)",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            badge(ui, &format!("REKOMENDASI {rec_name}: ID {rec_id}"), c.amber, c.amber_bg);
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr(
                lang,
                "Menjalankan Armbian dari eMMC internal jauh lebih cepat dan tahan lama dibanding MicroSD (mencegah SD card korup saat CasaOS & Docker berjalan 24/7).",
                "Running Armbian from internal eMMC is faster and much more reliable than MicroSD for 24/7 CasaOS & Docker workloads.",
            ))
            .size(11.8)
            .color(c.text_secondary),
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Board ID (armbian-install):").size(12.0).color(c.text));
            ui.add(
                egui::TextEdit::singleline(&mut app.stb_emmc_board_id_input)
                    .desired_width(70.0)
                    .hint_text(rec_id),
            );
            let connected_ip = !app.stb_ssh_config.host.trim().is_empty();
            if primary_button(
                ui,
                c,
                tr(lang, "Install ke eMMC (ext4)", "Install to eMMC (ext4)"),
                connected_ip && !app.stb_ssh_busy,
                c.accent_btn,
            )
            .clicked()
            {
                trigger_emmc_install = true;
            }
            if ui
                .add_enabled(
                    connected_ip && !app.stb_ssh_busy,
                    egui::Button::new(tr(lang, "Update Sistem (apt upgrade)", "System Update (apt upgrade)")),
                )
                .clicked()
            {
                trigger_apt_update = true;
            }
            if ui
                .add_enabled(
                    connected_ip && !app.stb_ssh_busy,
                    egui::Button::new(
                        RichText::new(tr(lang, "Poweroff STB (Cabut SD)", "Poweroff STB (Remove SD)"))
                            .color(c.amber),
                    ),
                )
                .clicked()
            {
                trigger_poweroff = true;
            }
        });
    });

    ui.add_space(10.0);

    // 4. 1-Click Home Server Stacks Grid (Cockpit, Dockge, CasaOS, OMV, 1Panel, Docker, Portainer, AdGuard, Tailscale)
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "3. 1-Klik Install Panel & Home Server (Debian / Ubuntu Armbian)",
                    "3. 1-Click Panel & Home Server Installer (Debian / Ubuntu Armbian)",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
            badge(ui, "CURATED BY METRI", c.blue, c.blue_bg);
        });
        ui.add_space(6.0);

        if profile.as_ref().is_some_and(|p| p.is_openwrt()) {
            Frame::new()
                .fill(c.blue_bg)
                .stroke(Stroke::new(1.0, c.border_strong))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(
                            "Profil terpilih adalah OpenWrt / ImmortalWrt: panel web LuCI sudah terpasang bawaan di http://192.168.1.1 (user: root, pass: password). Stack apt/Docker di bawah khusus untuk OS Armbian Debian/Ubuntu.",
                        )
                        .size(11.4)
                        .color(c.text),
                    );
                });
            ui.add_space(6.0);
        }

        ui.horizontal_wrapped(|ui| {
            for (cat_id, cat_label) in [
                ("", tr(lang, "Semua Stack", "All Stacks")),
                (
                    "lightweight",
                    tr(lang, "Hemat eMMC 8GB (Cockpit + Dockge)", "Lightweight 8GB eMMC"),
                ),
                (
                    "cloud_nas",
                    tr(lang, "Cloud & NAS (CasaOS / OMV / 1Panel)", "Cloud & NAS"),
                ),
                ("docker_net", tr(lang, "Docker, DNS & VPN", "Docker, DNS & VPN")),
            ] {
                let active = app.stb_stack_filter == cat_id;
                if ui
                    .selectable_label(active, RichText::new(cat_label).size(11.6))
                    .clicked()
                {
                    app.stb_stack_filter = cat_id.to_string();
                }
            }
        });
        ui.add_space(8.0);

        let filtered_stacks: Vec<StbServerStack> = stacks
            .into_iter()
            .filter(|s| {
                app.stb_stack_filter.is_empty()
                    || s.category.eq_ignore_ascii_case(&app.stb_stack_filter)
            })
            .collect();

        let ip_ready = !app.stb_ssh_config.host.trim().is_empty();
        let host_ip = app.stb_ssh_config.host.trim().to_string();

        for pair in filtered_stacks.chunks(2) {
            ui.columns(2, |cols| {
                for (i, stack) in pair.iter().enumerate() {
                    subtle_card_frame(c).show(&mut cols[i], |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&stack.name).size(13.0).strong().color(c.text));
                            let (fg, bg) = if stack.id == "cockpit" || stack.id == "casaos" {
                                (c.green, c.green_bg)
                            } else if stack.id == "omv" || stack.id == "1panel" {
                                (c.amber, c.amber_bg)
                            } else {
                                (c.blue, c.blue_bg)
                            };
                            badge(ui, &stack.badge, fg, bg);
                            if stack.port > 0 {
                                badge(ui, &format!(":{}", stack.port), c.muted, c.bg_card);
                            }
                            if stack.min_ram_mb > 0 {
                                badge(
                                    ui,
                                    &format!("≥{}MB RAM", stack.min_ram_mb),
                                    c.muted,
                                    c.bg_card,
                                );
                            }
                        });
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(&stack.description)
                                .size(11.4)
                                .color(c.text_secondary),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if primary_button(
                                ui,
                                c,
                                if app.stb_ssh_busy {
                                    tr(lang, "Sedang berjalan...", "Running...")
                                } else {
                                    tr(lang, "Install 1-Klik", "1-Click Install")
                                },
                                ip_ready && !app.stb_ssh_busy,
                                if stack.id == "cockpit" || stack.id == "casaos" {
                                    c.accent_btn
                                } else {
                                    c.blue
                                },
                            )
                            .clicked()
                            {
                                trigger_install_stack = Some(stack.clone());
                            }
                            if let Some(url) = stack.resolved_dashboard_url(&host_ip)
                                && ui.button(format!("Buka {url} ↗")).clicked()
                            {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                            }
                        });
                    });
                }
            });
            ui.add_space(6.0);
        }
    });

    // 5. Last SSH Result + Live Provisioning Terminal Log
    if let Some(ref res) = app.stb_last_ssh_result {
        ui.add_space(10.0);
        let (bg, border, fg) = if res.success {
            (c.green_bg, c.green_border, c.green)
        } else {
            (c.amber_bg, c.amber_border, c.amber)
        };
        Frame::new()
            .fill(bg)
            .stroke(Stroke::new(1.2, border))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        if res.success {
                            "SELESAI"
                        } else {
                            "PERIKSA LOG"
                        },
                        fg,
                        c.bg_card,
                    );
                    ui.label(
                        RichText::new(&res.summary)
                            .size(12.2)
                            .strong()
                            .color(c.text),
                    );
                    if let Some(ref url) = res.dashboard_url
                        && ui.button(format!("Buka Dashboard {url} ↗")).clicked()
                    {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                });
            });
    }

    if !app.stb_ssh_logs.is_empty() || app.stb_ssh_busy {
        ui.add_space(10.0);
        card_frame(c).show(ui, |ui| {
            ui.horizontal(|ui| {
                if app.stb_ssh_busy {
                    ui.spinner();
                }
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Live Output Provisioning SSH",
                        "Live SSH Provisioning Output",
                    ))
                    .size(12.5)
                    .strong()
                    .color(c.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(tr(lang, "Bersihkan Log", "Clear Logs"))
                        .clicked()
                    {
                        app.stb_ssh_logs.clear();
                    }
                    if ui
                        .small_button(tr(lang, "Salin Log", "Copy Logs"))
                        .clicked()
                    {
                        ui.ctx().copy_text(app.stb_ssh_logs.join("\n"));
                    }
                });
            });
            ui.add_space(4.0);
            Frame::new()
                .fill(if c.dark {
                    Color32::from_rgb(10, 16, 14)
                } else {
                    Color32::from_rgb(24, 36, 31)
                })
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("stb_ssh_live_log_scroll")
                        .max_height(210.0)
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            for line in &app.stb_ssh_logs {
                                ui.label(
                                    RichText::new(line)
                                        .monospace()
                                        .size(11.0)
                                        .color(Color32::from_rgb(208, 232, 220)),
                                );
                            }
                        });
                });
        });
    }

    // Dispatch actions
    if trigger_scan_lan {
        app.trigger_stb_lan_scan();
    }
    if trigger_probe_ssh {
        app.trigger_stb_ssh_probe();
    }
    if trigger_open_terminal {
        let hint_id = app.stb_emmc_board_id_input.clone();
        match stb_ssh::launch_interactive_ssh_terminal(&app.stb_ssh_config, Some(&hint_id)) {
            Ok(msg) => app.toast = Some((msg, c.green)),
            Err(e) => app.toast = Some((e, c.red)),
        }
    }
    if trigger_emmc_install {
        app.trigger_stb_emmc_install();
    }
    if trigger_apt_update {
        app.trigger_stb_system_update();
    }
    if trigger_poweroff {
        app.trigger_stb_poweroff();
    }
    if let Some(stack) = trigger_install_stack {
        app.trigger_stb_install_stack(stack);
    }
}

fn render_live_telemetry_cards(ui: &mut Ui, c: &ThemeColors, tel: &StbLiveTelemetry) {
    ui.columns(3, |cols| {
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                status_dot(ui, c.green, 5.0);
                ui.label(
                    RichText::new("BOARD & ARMBIAN OS")
                        .size(10.5)
                        .strong()
                        .color(c.muted),
                );
            });
            ui.label(
                RichText::new(&tel.hostname)
                    .size(14.5)
                    .strong()
                    .color(c.text),
            );
            ui.label(RichText::new(&tel.os_pretty).size(11.5).color(c.green));
            ui.label(
                RichText::new(format!(
                    "Kernel {} ({})\n{}",
                    tel.kernel,
                    tel.arch,
                    if tel.board_model.is_empty() {
                        &tel.ip_addr
                    } else {
                        &tel.board_model
                    }
                ))
                .monospace()
                .size(10.8)
                .color(c.text_secondary),
            );
        });

        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("SUHU SOC & RAM")
                    .size(10.5)
                    .strong()
                    .color(c.muted),
            );
            if let Some(temp) = tel.cpu_temp_c {
                let tcol = if temp >= 72.0 {
                    c.red
                } else if temp >= 58.0 {
                    c.amber
                } else {
                    c.green
                };
                ui.label(
                    RichText::new(format!("{temp:.1} °C"))
                        .size(16.0)
                        .strong()
                        .color(tcol),
                );
            } else {
                ui.label(RichText::new("Suhu N/A").size(14.0).color(c.muted));
            }
            ui.add_space(4.0);
            ui.add(
                ProgressBar::new(tel.ram_usage_ratio())
                    .text(format!("RAM {} / {} MB", tel.ram_used_mb, tel.ram_total_mb)),
            );
            if !tel.uptime_human.is_empty() {
                ui.label(RichText::new(&tel.uptime_human).size(10.8).color(c.muted));
            }
        });

        card_frame(c).show(&mut cols[2], |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("MEDIA BOOT & SERVER STACK")
                    .size(10.5)
                    .strong()
                    .color(c.muted),
            );
            ui.horizontal_wrapped(|ui| {
                let (fg, bg) = if tel.booting_from_emmc {
                    (c.green, c.green_bg)
                } else {
                    (c.amber, c.amber_bg)
                };
                badge(ui, tel.boot_media_label(), fg, bg);
                if tel.docker_installed {
                    badge(ui, "DOCKER", c.blue, c.blue_bg);
                }
                if tel.casaos_installed {
                    badge(ui, "CASAOS", c.green, c.green_bg);
                }
                if tel.armbian_install_ready {
                    badge(ui, "eMMC READY", c.amber, c.amber_bg);
                }
            });
            ui.add_space(3.0);
            ui.label(
                RichText::new(format!(
                    "Root: {} ({} terpakai {})\neMMC: {} ({})",
                    tel.root_source,
                    tel.root_size,
                    tel.root_used_pct,
                    tel.emmc_device.as_deref().unwrap_or("Tidak terdeteksi"),
                    tel.emmc_size.as_deref().unwrap_or("-")
                ))
                .monospace()
                .size(10.8)
                .color(c.text_secondary),
            );
        });
    });
}
