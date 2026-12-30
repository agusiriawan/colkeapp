use crate::app::{ActiveTab, ColkeApp, HelpGuideTrack, SetupBrand, UsbGuideBrand};
use crate::i18n::{Language, tr};
use crate::models::{AdbConnectionState, DeviceFormFactor};
use crate::ui::{
    DeckCardSpec, ThemeColors, ToolIconKind, badge, card_frame, deck_card, primary_button,
    section_kicker, status_dot, subtle_card_frame, tool_icon,
};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

#[derive(Default)]
struct HelpActions {
    download_adb: bool,
    open_wireless: bool,
    rescan: bool,
    goto_tab: Option<ActiveTab>,
    toggle_dry_run: bool,
}

pub fn render(app: &mut ColkeApp, ui: &mut Ui) {
    let c = app.colors();
    let lang = app.settings.language;

    let adb_ready = !app.adb_version_text.to_lowercase().contains("not found")
        && !app.adb_version_text.to_lowercase().contains("gagal")
        && !app.adb_version_text.to_lowercase().contains("missing")
        && !app.adb_version_text.to_lowercase().contains("checking");

    let conn_state = app
        .active_device_info
        .as_ref()
        .map(|d| d.connection_state.clone());
    let active_form_factor = app.active_device_info.as_ref().map(|d| d.form_factor);

    let mut actions = HelpActions::default();

    ScrollArea::vertical()
        .id_salt("help_panduan_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. COMPACT STUDIO HEADER BAR
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    section_kicker(
                        ui,
                        &c,
                        tr(lang, "PANDUAN", "GUIDE"),
                        tr(
                            lang,
                            "Pusat Panduan Lengkap: Debloat HP / Tablet, Flashing STB & Car Head Unit",
                            "Interactive Playbook: Phone / Tablet Debloat, STB Flashing & Car Head Unit",
                        ),
                        c.green,
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        tool_icon(ui, ToolIconKind::InfoSpark, 28.0, c.green, c.green_bg, true);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Panduan Persiapan & Penggunaan ColkeApp",
                                "ColkeApp Setup & Operation Guide",
                            ))
                            .size(19.5)
                            .strong()
                            .color(c.text),
                        );
                        badge(
                            ui,
                            tr(lang, "HP / TABLET", "PHONE / TABLET"),
                            c.accent,
                            c.bg_card_alt,
                        );
                        badge(ui, "STB ARMBIAN", c.blue, c.blue_bg);
                        badge(ui, "CAR HEAD UNIT", c.green, c.green_bg);
                    });
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let busy = app.is_busy();
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Buka Wi-Fi ADB", "Open Wi-Fi ADB"),
                        true,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        actions.open_wireless = true;
                    }
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(tr(lang, "Scan Ulang", "Rescan")),
                        )
                        .clicked()
                    {
                        actions.rescan = true;
                    }
                });
            });

            ui.add_space(10.0);

            // 2. COMPACT 3-CARD LIVE READINESS STRIP
            render_readiness_strip(
                app,
                ui,
                &c,
                lang,
                adb_ready,
                conn_state.as_ref(),
                active_form_factor,
                &mut actions,
            );

            ui.add_space(12.0);

            // 3. INTERACTIVE 3-TRACK GUIDE SELECTOR (DECK CARDS)
            render_track_selector(app, ui, &c, lang, active_form_factor);

            ui.add_space(12.0);

            // 4. FOCUSED CONTENT FOR THE SELECTED GUIDE TRACK
            match app.help_guide_track {
                HelpGuideTrack::PhoneTablet => {
                    render_track_phone_tablet(app, ui, &c, lang, &mut actions);
                }
                HelpGuideTrack::StbFlashing => {
                    render_track_stb_flashing(ui, &c, lang, &mut actions);
                }
                HelpGuideTrack::CarHeadUnit => {
                    render_track_car_head_unit(ui, &c, lang, &mut actions);
                }
            }
        });

    if actions.download_adb {
        app.trigger_download_adb();
    }
    if actions.open_wireless {
        app.show_wireless_modal = true;
    }
    if actions.rescan {
        app.trigger_full_refresh();
    }
    if let Some(tab) = actions.goto_tab {
        app.active_tab = tab;
    }
    if actions.toggle_dry_run {
        app.dry_run = !app.dry_run;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_readiness_strip(
    app: &ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    adb_ready: bool,
    conn_state: Option<&AdbConnectionState>,
    active_form_factor: Option<DeviceFormFactor>,
    actions: &mut HelpActions,
) {
    ui.columns(3, |cols| {
        // Card 1: ADB Engine
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(92.0);
            ui.horizontal(|ui| {
                status_dot(ui, if adb_ready { c.green } else { c.red }, 4.5);
                ui.label(
                    RichText::new(tr(lang, "1. ADB DI KOMPUTER", "1. ADB ENGINE"))
                        .size(10.8)
                        .strong()
                        .color(c.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if adb_ready {
                        badge(ui, tr(lang, "SIAP", "READY"), c.green, c.green_bg);
                    } else {
                        badge(
                            ui,
                            tr(lang, "PERLU INSTALL", "NEEDS INSTALL"),
                            c.red,
                            c.red_bg,
                        );
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(&app.adb_version_text)
                    .monospace()
                    .size(11.0)
                    .color(c.text),
            );
            ui.add_space(4.0);
            if adb_ready {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Siap untuk HP, Tablet, STB multiboot ADB & Car Head Unit.",
                        "Ready for phones, tablets, STB ADB multiboot & Car Head Units.",
                    ))
                    .size(11.0)
                    .color(c.text_secondary),
                );
            } else if primary_button(
                ui,
                c,
                tr(lang, "Install ADB Resmi Google", "Install Official Google ADB"),
                !app.is_busy(),
                c.accent_btn,
            )
            .clicked()
            {
                actions.download_adb = true;
            }
        });

        // Card 2: Connected Device
        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(92.0);
            let (dot_col, status_lbl, status_bg, msg) = match conn_state {
                Some(AdbConnectionState::Device) => {
                    let ff_lbl = active_form_factor
                        .map(|ff| ff.full_label(lang))
                        .unwrap_or("Android");
                    (
                        c.green,
                        tr(lang, "TERHUBUNG", "CONNECTED"),
                        c.green_bg,
                        format!(
                            "{ff_lbl} {}!",
                            tr(
                                lang,
                                "terotorisasi — siap langsung masuk ke Presets atau Tools",
                                "authorized — ready to jump into Presets or Tools",
                            )
                        ),
                    )
                }
                Some(AdbConnectionState::Unauthorized) => (
                    c.amber,
                    tr(lang, "BELUM DIIZINKAN", "UNAUTHORIZED"),
                    c.amber_bg,
                    tr(
                        lang,
                        "Buka layar perangkat → centang 'Always allow' lalu tekan ALLOW / IZINKAN.",
                        "Unlock device screen → check 'Always allow' and tap ALLOW.",
                    )
                    .to_string(),
                ),
                _ => (
                    c.amber,
                    tr(lang, "SIAGA", "STANDBY"),
                    c.amber_bg,
                    tr(
                        lang,
                        "Pilih salah satu jalur panduan di bawah sesuai perangkat Anda (USB / Wi-Fi / SD Card).",
                        "Pick a guide track below for your device (USB / Wi-Fi / SD Card).",
                    )
                    .to_string(),
                ),
            };
            ui.horizontal(|ui| {
                status_dot(ui, dot_col, 4.5);
                ui.label(
                    RichText::new(tr(lang, "2. STATUS PERANGKAT", "2. DEVICE STATUS"))
                        .size(10.8)
                        .strong()
                        .color(c.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    badge(ui, status_lbl, dot_col, status_bg);
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new(msg).size(11.1).color(c.text_secondary));
            if matches!(conn_state, Some(AdbConnectionState::Device)) {
                ui.add_space(3.0);
                if ui
                    .small_button(tr(lang, "Buka Tab Presets ->", "Open Presets ->"))
                    .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::Presets);
                }
            }
        });

        // Card 3: Safety & Dry Run
        card_frame(c).show(&mut cols[2], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(92.0);
            ui.horizontal(|ui| {
                status_dot(ui, c.green, 4.5);
                ui.label(
                    RichText::new(tr(lang, "3. KEAMANAN & SIMULASI", "3. SAFETY & DRY RUN"))
                        .size(10.8)
                        .strong()
                        .color(c.muted),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if app.dry_run {
                        badge(
                            ui,
                            tr(lang, "DRY RUN AKTIF", "DRY RUN ACTIVE"),
                            c.blue,
                            c.blue_bg,
                        );
                    } else {
                        badge(
                            ui,
                            tr(lang, "AUTO-BACKUP AKTIF", "AUTO-BACKUP ON"),
                            c.green,
                            c.green_bg,
                        );
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Debloat 100% non-root + 1-click restore. Flash STB mengunci disk OS komputer otomatis.",
                    "Debloat is 100% non-root + 1-click restore. STB Flasher hard-locks internal OS disks.",
                ))
                .size(11.0)
                .color(c.text_secondary),
            );
            ui.add_space(3.0);
            if ui
                .small_button(if app.dry_run {
                    tr(lang, "Matikan Mode Simulasi", "Disable Dry Run")
                } else {
                    tr(lang, "Coba Mode Simulasi (Dry Run)", "Try Safe Dry Run")
                })
                .clicked()
            {
                actions.toggle_dry_run = true;
            }
        });
    });
}

fn render_track_selector(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    active_form_factor: Option<DeviceFormFactor>,
) {
    let connected_track = active_form_factor.map(HelpGuideTrack::from_form_factor);

    ui.columns(3, |cols| {
        let phone_sel = app.help_guide_track == HelpGuideTrack::PhoneTablet;
        let phone_pill = if connected_track == Some(HelpGuideTrack::PhoneTablet) {
            tr(lang, "TERDETEKSI", "DETECTED").to_string()
        } else {
            tr(lang, "NON-ROOT · 4 LANGKAH", "NON-ROOT · 4 STEPS").to_string()
        };
        let s1 = DeckCardSpec {
            icon: ToolIconKind::Smartphone,
            title: tr(lang, "Debloat HP & Tablet", "Phone & Tablet Debloat"),
            subtitle: tr(
                lang,
                "Xiaomi, Samsung, Oppo, Vivo, Infinix, Pixel & Tab",
                "Xiaomi, Samsung, Oppo, Vivo, Infinix, Pixel & Tablets",
            ),
            accent: c.accent,
            icon_bg: c.green_bg,
            pill_text: phone_pill,
            pill_fg: if connected_track == Some(HelpGuideTrack::PhoneTablet) {
                c.green
            } else {
                c.accent
            },
            pill_bg: c.green_bg,
            metric_left: tr(
                lang,
                "USB / Wi-Fi ADB + Presets",
                "USB / Wi-Fi ADB + Presets",
            )
            .into(),
            metric_right: tr(lang, "1-Click Restore ✓", "1-Click Restore ✓").into(),
            progress: Some(if phone_sel { 1.0 } else { 0.35 }),
            selected: phone_sel,
            clickable: true,
        };
        if deck_card(&mut cols[0], c, "help_track_phone", &s1) {
            app.help_guide_track = HelpGuideTrack::PhoneTablet;
            if app.active_device_info.is_none()
                && matches!(
                    app.setup_brand,
                    SetupBrand::StbBox | SetupBrand::CarHeadUnit
                )
            {
                app.setup_brand = SetupBrand::Xiaomi;
            }
            if app.usb_guide_brand == UsbGuideBrand::CarHeadUnit {
                app.usb_guide_brand = UsbGuideBrand::Xiaomi;
            }
        }

        let stb_sel = app.help_guide_track == HelpGuideTrack::StbFlashing;
        let stb_pill = if connected_track == Some(HelpGuideTrack::StbFlashing) {
            tr(lang, "TERDETEKSI", "DETECTED").to_string()
        } else {
            tr(lang, "ARMBIAN · 4 FASE", "ARMBIAN · 4 PHASES").to_string()
        };
        let s2 = DeckCardSpec {
            icon: ToolIconKind::HardDrive,
            title: tr(lang, "Proses Flashing STB", "STB Flashing Guide"),
            subtitle: tr(
                lang,
                "HG680-P, B860H, Auto-DTB, Multiboot & Server",
                "HG680-P, B860H, Auto-DTB, Multiboot & Server",
            ),
            accent: c.blue,
            icon_bg: c.blue_bg,
            pill_text: stb_pill,
            pill_fg: c.blue,
            pill_bg: c.blue_bg,
            metric_left: "SD/USB + uEnv.txt + SSH".into(),
            metric_right: "CasaOS / OMV / Docker".into(),
            progress: Some(if stb_sel { 1.0 } else { 0.35 }),
            selected: stb_sel,
            clickable: true,
        };
        if deck_card(&mut cols[1], c, "help_track_stb", &s2) {
            app.help_guide_track = HelpGuideTrack::StbFlashing;
            if app.active_device_info.is_none() {
                app.setup_brand = SetupBrand::StbBox;
            }
        }

        let hu_sel = app.help_guide_track == HelpGuideTrack::CarHeadUnit;
        let hu_pill = if connected_track == Some(HelpGuideTrack::CarHeadUnit) {
            tr(lang, "TERDETEKSI", "DETECTED").to_string()
        } else {
            "CRITICAL SHIELD".to_string()
        };
        let s3 = DeckCardSpec {
            icon: ToolIconKind::ShieldCheck,
            title: tr(lang, "Debloat Car Head Unit", "Car Head Unit Debloat"),
            subtitle: tr(
                lang,
                "Android 14 · 9\"/10\" · Pioneer, FYT, TS10/TS18",
                "Android 14 · 9\"/10\" · Pioneer, FYT, TS10/TS18",
            ),
            accent: c.green,
            icon_bg: c.green_bg,
            pill_text: hu_pill,
            pill_fg: c.green,
            pill_bg: c.green_bg,
            metric_left: tr(lang, "Hotspot Wi-Fi / Dual USB", "Hotspot Wi-Fi / Dual USB").into(),
            metric_right: "CarPlay · AA · SWC ✓".into(),
            progress: Some(if hu_sel { 1.0 } else { 0.35 }),
            selected: hu_sel,
            clickable: true,
        };
        if deck_card(&mut cols[2], c, "help_track_carhu", &s3) {
            app.help_guide_track = HelpGuideTrack::CarHeadUnit;
            app.usb_guide_brand = UsbGuideBrand::CarHeadUnit;
            if app.active_device_info.is_none() {
                app.setup_brand = SetupBrand::CarHeadUnit;
            }
        }
    });
}

// ============================================================================
// TRACK 1: PANDUAN DEBLOAT HP & TABLET
// ============================================================================

fn render_track_phone_tablet(
    app: &mut ColkeApp,
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    actions: &mut HelpActions,
) {
    // 1A. Per-Brand USB Debugging Preparation
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            tool_icon(ui, ToolIconKind::Smartphone, 28.0, c.accent, c.green_bg, true);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "A. Persiapan USB Debugging HP & Tablet Berdasarkan Merek",
                        "A. Phone & Tablet USB Debugging Setup by Brand",
                    ))
                    .size(14.8)
                    .strong()
                    .color(c.text),
                );
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Aktifkan Developer Options & USB Debugging terlebih dahulu (berlaku sama untuk HP maupun Tablet Android seperti Redmi Pad / Galaxy Tab).",
                        "Enable Developer Options & USB Debugging first (works identically on Android phones and tablets like Redmi Pad / Galaxy Tab).",
                    ))
                    .size(11.6)
                    .color(c.text_secondary),
                );
            });
        });

        ui.add_space(9.0);

        let selected_brand = if app.usb_guide_brand == UsbGuideBrand::CarHeadUnit {
            UsbGuideBrand::Xiaomi
        } else {
            app.usb_guide_brand
        };

        ui.horizontal_wrapped(|ui| {
            for b in [
                UsbGuideBrand::Xiaomi,
                UsbGuideBrand::Samsung,
                UsbGuideBrand::OppoRealme,
                UsbGuideBrand::VivoIqoo,
                UsbGuideBrand::InfinixTecno,
                UsbGuideBrand::PixelStock,
            ] {
                let active = selected_brand == b;
                let lbl = if b == UsbGuideBrand::PixelStock {
                    tr(lang, "Pixel / Tablet Stock", "Pixel / Stock Tablet")
                } else {
                    b.label()
                };
                let btn = egui::Button::new(
                    RichText::new(lbl)
                        .size(12.0)
                        .strong()
                        .color(if active { c.btn_on_solid } else { c.text }),
                )
                .fill(if active { c.accent_btn } else { c.bg_card_alt })
                .stroke(Stroke::new(1.0, if active { c.accent_btn } else { c.border }))
                .corner_radius(CornerRadius::same(7));
                if ui.add(btn).clicked() {
                    app.usb_guide_brand = b;
                }
            }
        });

        ui.add_space(9.0);
        render_phone_brand_guide(ui, c, lang, selected_brand);
    });

    ui.add_space(12.0);

    // 1B. 4-Step Debloat Workflow for Phones & Tablets
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "B. Alur Debloat HP & Tablet dalam 4 Langkah Aman",
                    "B. Safe 4-Step Phone & Tablet Debloat Workflow",
                ))
                .size(14.5)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(tr(lang, "Buka History ->", "Open History ->"))
                    .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::History);
                }
                if ui
                    .small_button(tr(lang, "Buka Tools ->", "Open Tools ->"))
                    .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::Tools);
                }
                if primary_button(
                    ui,
                    c,
                    tr(lang, "Mulai di Presets ->", "Start in Presets ->"),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::Presets);
                }
            });
        });

        ui.add_space(8.0);
        let flow = [
            (
                "1",
                tr(lang, "Hubungkan USB / Wi-Fi", "Connect USB / Wi-Fi"),
                tr(
                    lang,
                    "Colok kabel data USB (ubah ke Transfer File / MTP) atau hubungkan via Wi-Fi ADB Android 11+, lalu klik Allow pada pop-up RSA di layar HP/Tablet.",
                    "Plug a USB data cable (File Transfer / MTP) or pair via Android 11+ Wi-Fi ADB, then tap Allow on the RSA prompt.",
                ),
            ),
            (
                "2",
                tr(lang, "Cek Kesiapan & Shield", "Verify Readiness & Shield"),
                tr(
                    lang,
                    "Buka tab Device Check. Pastikan status SUPPORTED, lihat jumlah game auto-install (GetApps / Palm Store), dan pastikan Bootloop Guard aktif.",
                    "Open Device Check. Confirm SUPPORTED status, inspect auto-installed games, and verify Bootloop Guard is active.",
                ),
            ),
            (
                "3",
                tr(lang, "Pilih Preset / Paket", "Pick Preset or Packages"),
                tr(
                    lang,
                    "Pilih preset aman sesuai merek di tab Presets (atau seleksi manual di Packages berdasarkan ukuran APK terbesar). Aktifkan Dry Run bila ingin simulasi dulu.",
                    "Pick a curated brand preset in Presets (or select manually in Packages sorted by largest APK). Use Dry Run to simulate first.",
                ),
            ),
            (
                "4",
                tr(lang, "Boost & 1-Click Restore", "Boost & 1-Click Restore"),
                tr(
                    lang,
                    "Lanjutkan di tab Tools (Quick Boost 0.5x, Private DNS, Cache & RAM) untuk performa maksimal. Salah hapus? Pulihkan 1 klik kapan saja lewat History.",
                    "Follow up in Tools (0.5x Quick Boost, Private DNS, Cache & RAM) for peak speed. Need an app back? Restore in 1 click from History.",
                ),
            ),
        ];
        render_four_step_cards(ui, c, &flow);
    });

    ui.add_space(12.0);

    // 1C. Wi-Fi ADB + Quick FAQ (2 Columns)
    ui.columns(2, |cols| {
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Bolt, 24.0, c.blue, c.blue_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Koneksi Tanpa Kabel (Wi-Fi ADB Android 11–16)",
                        "Cable-Free Wi-Fi ADB (Android 11–16)",
                    ))
                    .size(13.8)
                    .strong()
                    .color(c.text),
                );
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "1. Sambungkan PC/Mac dan HP/Tablet ke jaringan Wi-Fi yang sama.\n\
                     2. Masuk Opsi Pengembang → aktifkan 'Wireless Debugging' (Debugging Nirkabel).\n\
                     3. Ketuk teks 'Wireless Debugging' → pilih 'Pair device with pairing code'.\n\
                     4. Klik tombol di bawah → isi IP:Port & 6 digit Pairing Code → klik Pair & Connect.",
                    "1. Connect your PC/Mac and phone/tablet to the same Wi-Fi network.\n\
                     2. Open Developer Options → enable 'Wireless Debugging'.\n\
                     3. Tap 'Wireless Debugging' → select 'Pair device with pairing code'.\n\
                     4. Click below → enter IP:Port & 6-digit Pairing Code → click Pair & Connect.",
                ))
                .size(11.5)
                .color(c.text_secondary),
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(
                    ui,
                    c,
                    tr(lang, "Buka Modal Wi-Fi ADB", "Open Wi-Fi ADB Modal"),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    actions.open_wireless = true;
                }
                ui.hyperlink_to(
                    RichText::new(tr(
                        lang,
                        "Driver USB OEM Windows ->",
                        "Windows OEM USB Drivers ->",
                    ))
                    .size(11.4)
                    .color(c.blue)
                    .strong(),
                    "https://developer.android.com/studio/run/oem-usb",
                );
            });
        });

        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::ShieldCheck, 24.0, c.amber, c.amber_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "FAQ Cepat HP & Tablet",
                        "Phone & Tablet Quick FAQ",
                    ))
                    .size(13.8)
                    .strong()
                    .color(c.text),
                );
            });
            ui.add_space(6.0);
            let faqs = [
                (
                    tr(lang, "HP / Tablet tidak terbaca lewat USB?", "Device not detected over USB?"),
                    tr(
                        lang,
                        "Pastikan kabel mendukung data (bukan kabel charger saja), ubah mode USB ke Transfer File (MTP), dan di Windows install driver USB merek HP Anda.",
                        "Use a data-capable cable (not charge-only), set USB mode to File Transfer (MTP), and install the OEM USB driver on Windows.",
                    ),
                ),
                (
                    tr(lang, "Muncul status UNAUTHORIZED?", "Showing UNAUTHORIZED?"),
                    tr(
                        lang,
                        "Buka kunci layar lalu tekan Allow pada dialog RSA. Jika tidak muncul, klik 'Revoke USB debugging authorizations' lalu colok ulang kabel.",
                        "Unlock your screen and tap Allow on the RSA dialog. If missing, tap 'Revoke USB debugging authorizations' and replug.",
                    ),
                ),
                (
                    tr(lang, "Apakah aman dari bootloop & garansi?", "Safe from bootloop & warranty-safe?"),
                    tr(
                        lang,
                        "Ya! Paket inti OEM (SecurityCenter, SystemUI, Launcher, Knox, FindDevice) dikunci merah. Debloat bekerja di --user 0 tanpa root & tanpa unlock bootloader.",
                        "Yes! Core OEM packages (SecurityCenter, SystemUI, Launcher, Knox) are hard-locked. Runs on --user 0 with zero root or bootloader unlock.",
                    ),
                ),
            ];
            render_faq_list(ui, c, &faqs);
        });
    });
}

// ============================================================================
// TRACK 2: PANDUAN PROSES FLASHING STB (ARMBIAN SERVER)
// ============================================================================

fn render_track_stb_flashing(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    actions: &mut HelpActions,
) {
    // 2A. Hardware Requirements & Flasher Safety Guards (2 Equal Cards)
    ui.columns(2, |cols| {
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(152.0);
            ui.horizontal_wrapped(|ui| {
                tool_icon(ui, ToolIconKind::HardDrive, 26.0, c.blue, c.blue_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "A. Persiapan Perangkat & Media STB",
                        "A. STB Hardware & Media Checklist",
                    ))
                    .size(14.2)
                    .strong()
                    .color(c.text),
                );
                badge(ui, "AMLOGIC S905X/X2", c.blue, c.blue_bg);
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "• Unit STB Didukung: FiberHome HG680-P (S905X), ZTE B860H v1/v2/v5, HG680-FJ, X96 Mini, dan STB Amlogic yang terdaftar di katalog Metri.\n\
                     • Media Boot: MicroSD Class 10 / UHS-1 (8–32 GB, disarankan merek original) atau USB Flashdisk + Card Reader yang stabil.\n\
                     • Jaringan & Kabel: Kabel LAN Ethernet ke router (wajib disarankan saat setup awal SSH) + kabel HDMI (opsional untuk pantau boot).\n\
                     • Alat Bantu Multiboot: Tusuk gigi / pin kecil untuk menekan tombol Reset tersembunyi di dalam lubang jack AV (bila ADB Android belum aktif).",
                    "• Supported STBs: FiberHome HG680-P (S905X), ZTE B860H v1/v2/v5, HG680-FJ, X96 Mini, and Amlogic boxes listed in Metri Catalog.\n\
                     • Boot Media: Class 10 / UHS-1 MicroSD (8–32 GB, genuine brand recommended) or USB Flash Drive + reliable reader.\n\
                     • Network & Display: Ethernet LAN cable to your router (strongly recommended for first SSH setup) + optional HDMI monitor.\n\
                     • Multiboot Trigger: Toothpick/pin for the recessed Reset switch inside the AV port (if Android ADB is not enabled).",
                ))
                .size(11.4)
                .color(c.text_secondary),
            );
        });

        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(152.0);
            ui.horizontal_wrapped(|ui| {
                tool_icon(ui, ToolIconKind::ShieldCheck, 26.0, c.green, c.green_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Lapisan Keamanan Flasher ColkeApp",
                        "ColkeApp Flasher Safety Layers",
                    ))
                    .size(14.2)
                    .strong()
                    .color(c.text),
                );
                badge(
                    ui,
                    tr(lang, "UJI UNIT FISIK", "HARDWARE BETA"),
                    c.amber,
                    c.amber_bg,
                );
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    lang,
                    "• Kunci Disk OS Otomatis: Flasher hanya mendeteksi media Removable (MicroSD / USB) — drive sistem macOS/Windows/Linux dikunci permanen agar tidak pernah salah format.\n\
                     • Uji Aman dari MicroSD Dulu: Boot pertama berjalan sepenuhnya dari MicroSD tanpa menghapus Android di eMMC internal STB.\n\
                     • Auto-DTB & Bootloader: Konfigurasi `uEnv.txt` (DTB) dan `u-boot.ext` disuntikkan otomatis sesuai profil STB yang dipilih.\n\
                     • Catatan Rilis: Modul eksekusi STB Armbian Server saat ini sedang menjalani tahap finalisasi & verifikasi langsung pada unit fisik HG680-P sebelum dibuka penuh ke publik.",
                    "• System Disk Hard-Lock: Flasher lists strictly removable SD/USB targets — host OS disks are permanently excluded.\n\
                     • Non-Destructive SD Boot First: Initial boot runs entirely off MicroSD without wiping the STB's internal Android eMMC.\n\
                     • Auto-DTB & Bootloader: `uEnv.txt` (DTB) and `u-boot.ext` are configured automatically for the selected STB profile.\n\
                     • Release Note: The live STB Armbian Server execution studio is currently undergoing final physical HG680-P hardware verification before full public rollout.",
                ))
                .size(11.4)
                .color(c.text_secondary),
            );
        });
    });

    ui.add_space(12.0);

    // 2B. Official Amlogic .img.gz Download Sources & Filename Picker
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            tool_icon(ui, ToolIconKind::BackupZip, 26.0, c.green, c.green_bg, true);
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "B. Sumber Download Resmi Image Amlogic (.img.gz)",
                            "B. Official Amlogic (.img.gz) Image Sources",
                        ))
                        .size(14.3)
                        .strong()
                        .color(c.text),
                    );
                    badge(
                        ui,
                        tr(lang, "GITHUB OPHUB · SINKRON METRI", "GITHUB OPHUB · METRI SYNC"),
                        c.green,
                        c.green_bg,
                    );
                });
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Ambil image resmi dari GitHub Releases Ophub (atau tarik otomatis 1-klik dari katalog Metri Publish) sesuai SoC STB Anda:",
                        "Download official builds from Ophub GitHub Releases (or pull in 1 click via Metri Publish) matching your STB SoC:",
                    ))
                    .size(11.3)
                    .color(c.text_secondary),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(
                    RichText::new(tr(
                        lang,
                        "Ophub OpenWrt Releases ->",
                        "Ophub OpenWrt Releases ->",
                    ))
                    .size(11.5)
                    .strong()
                    .color(c.blue),
                    "https://github.com/ophub/amlogic-s9xxx-openwrt/releases",
                );
                ui.add_space(8.0);
                ui.hyperlink_to(
                    RichText::new(tr(
                        lang,
                        "Ophub Armbian Releases ->",
                        "Ophub Armbian Releases ->",
                    ))
                    .size(11.5)
                    .strong()
                    .color(c.green),
                    "https://github.com/ophub/amlogic-s9xxx-armbian/releases",
                );
            });
        });

        ui.add_space(8.0);
        ui.columns(3, |cols| {
            let targets = [
                (
                    "FiberHome HG680-P / B860H v1 & v2",
                    "S905X",
                    c.green,
                    c.green_bg,
                    "Armbian_*_amlogic_s905x_bookworm_*_server_*.img.gz",
                    "DTB: meson-gxl-s905x-p212.dtb",
                    tr(
                        lang,
                        "Debian 12 LTS Server paling stabil (CasaOS, Cockpit, OMV, Docker). Bisa juga varian trixie / noble.",
                        "Most stable Debian 12 LTS Server (CasaOS, Cockpit, OMV, Docker). Trixie / Noble also supported.",
                    ),
                ),
                (
                    "ZTE B860H v5",
                    "S905X2",
                    c.blue,
                    c.blue_bg,
                    "Armbian_*_amlogic_s905x2_bookworm_*_server_*.img.gz",
                    "DTB: meson-g12a-u200.dtb",
                    tr(
                        lang,
                        "Pilih tepat `s905x2` (bukan `s905x`) agar kernel, LAN & eMMC v5 terbaca penuh.",
                        "Pick `s905x2` (not `s905x`) so the v5 kernel, Ethernet & eMMC initialize cleanly.",
                    ),
                ),
                (
                    "OpenWrt / ImmortalWrt STB",
                    "S905X · ~340 MB",
                    c.amber,
                    c.amber_bg,
                    "openwrt_official_amlogic_s905x_k6.12.*_*.img.gz",
                    "DTB: meson-gxl-s905x-p212.dtb",
                    tr(
                        lang,
                        "OS Router & Server super ringan (~60 MB RAM) untuk Router, AdGuard DNS, Tailscale VPN & NAS ringan.",
                        "Ultra-light router/server OS (~60 MB RAM) for Router, AdGuard DNS, Tailscale VPN & mini NAS.",
                    ),
                ),
            ];
            for (i, (title, soc, fg, bg, pattern, dtb, desc)) in targets.into_iter().enumerate() {
                subtle_card_frame(c).show(&mut cols[i], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(114.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(title).size(12.0).strong().color(c.text));
                        badge(ui, soc, fg, bg);
                    });
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(c.bg_card)
                        .stroke(Stroke::new(1.0, c.border))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(7, 4))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new(pattern).monospace().size(10.3).color(c.accent));
                        });
                    ui.add_space(3.0);
                    ui.label(RichText::new(dtb).monospace().size(10.2).color(c.muted));
                    ui.add_space(2.0);
                    ui.label(RichText::new(desc).size(10.9).color(c.text_secondary));
                });
            }
        });

        ui.add_space(7.0);
        Frame::new()
            .fill(c.blue_bg)
            .stroke(Stroke::new(1.0, c.border_strong))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Tips: Pilih varian `bookworm` + `server` (bukan desktop/xfce). File `.img.gz` TIDAK perlu diekstrak manual — ColkeApp langsung men-dekompresi streaming ke MicroSD/USB sekaligus mem-patch `uEnv.txt` & `u-boot.ext` otomatis.",
                        "Tip: Pick the `bookworm` + `server` build (not desktop/xfce). Do NOT manually extract `.img.gz` — ColkeApp streams decompression directly to MicroSD/USB and auto-patches `uEnv.txt` & `u-boot.ext`.",
                    ))
                    .size(11.2)
                    .color(c.text),
                );
            });
    });

    ui.add_space(12.0);

    // 2C. 4-Phase STB Flashing Pipeline
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "C. Alur Lengkap Proses Flashing STB (4 Fase Terstruktur)",
                    "C. Complete 4-Phase STB Flashing Pipeline",
                ))
                .size(14.5)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                badge(ui, "SD CARD -> MULTIBOOT -> SSH -> eMMC", c.blue, c.blue_bg);
            });
        });

        ui.add_space(8.0);
        let phases = [
            (
                tr(lang, "FASE 1", "PHASE 1"),
                tr(lang, "Pilih Profil STB & OS", "Pick STB Profile & OS"),
                tr(
                    lang,
                    "Pilih tipe STB (misal HG680-P S905X) dan distro dari katalog Metri Publish: Armbian Debian Bookworm (ringan), Armbian + CasaOS, atau OpenWrt / ImmortalWrt. Unduh image `.img.gz` atau gunakan file lokal.",
                    "Select your STB profile (e.g. HG680-P S905X) and distro from Metri Publish: Armbian Debian Bookworm, Armbian + CasaOS, or OpenWrt. Download `.img.gz` or pick a local image.",
                ),
            ),
            (
                tr(lang, "FASE 2", "PHASE 2"),
                tr(lang, "Flash SD/USB + Auto-DTB", "Flash SD/USB + Auto-DTB"),
                tr(
                    lang,
                    "Masukkan MicroSD/USB ke komputer, pilih disk removable target, ketik token konfirmasi, lalu tulis image. ColkeApp otomatis menyiapkan `uEnv.txt` (`meson-gxl-s905x-p212.dtb`) & `u-boot.ext` di partisi BOOT.",
                    "Insert MicroSD/USB, select the removable target disk, enter the confirmation token, and flash. ColkeApp auto-configures `uEnv.txt` (`meson-gxl-s905x-p212.dtb`) & `u-boot.ext` on BOOT.",
                ),
            ),
            (
                tr(lang, "FASE 3", "PHASE 3"),
                tr(lang, "Aktifkan Multiboot STB", "Trigger STB Multiboot"),
                tr(
                    lang,
                    "Masukkan MicroSD ke STB + colok LAN. Picu multiboot dengan Cara A (ADB): jalankan `adb reboot update` tanpa bongkar, ATAU Cara B (Manual): tahan tombol Reset di dalam lubang AV 5–8 detik saat mencolok adaptor daya.",
                    "Insert MicroSD into STB + plug LAN. Trigger multiboot via Method A (ADB): `adb reboot update`, OR Method B (Manual): hold the recessed Reset button inside the AV jack for 5–8s while plugging power.",
                ),
            ),
            (
                tr(lang, "FASE 4", "PHASE 4"),
                tr(lang, "SSH, eMMC & Panel Server", "SSH, eMMC & Server Panel"),
                tr(
                    lang,
                    "Cek IP STB di router/LAN Scanner → login SSH default (`root` / `1234`), ganti password & buat user baru. Jika sudah stabil di SD, opsional salin permanen ke eMMC (`armbian-install`) lalu pasang CasaOS / OMV / Docker.",
                    "Find the STB IP on your router/LAN scanner → SSH in (`root` / `1234`), set a new password. Once stable on SD, optionally install permanently to eMMC (`armbian-install`) and deploy CasaOS / OMV / Docker.",
                ),
            ),
        ];
        render_four_step_cards(ui, c, &phases);
    });

    ui.add_space(12.0);

    // 2C. Lightweight Home Server Distros & STB Troubleshooting (2 Columns)
    ui.columns(2, |cols| {
        card_frame(c).show(&mut cols[0], |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Boxes, 24.0, c.green, c.green_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Pilihan Distro & Panel Home Server Ringan",
                        "Lightweight Debian Home Server Options",
                    ))
                    .size(13.8)
                    .strong()
                    .color(c.text),
                );
            });
            ui.add_space(6.0);
            let stacks = [
                (
                    "CasaOS",
                    "Port 80 • RAM ≥ 1 GB",
                    tr(
                        lang,
                        "Dashboard personal cloud modern dengan App Store Docker 1-klik (Jellyfin, Nextcloud, Pi-hole, Immich).",
                        "Modern personal cloud dashboard with 1-click Docker App Store (Jellyfin, Nextcloud, Pi-hole).",
                    ),
                ),
                (
                    "Cockpit",
                    "Port 9090 • RAM ≥ 512 MB",
                    tr(
                        lang,
                        "Panel administrasi Linux super ringan dari Red Hat untuk pantau CPU, storage, systemd & terminal web.",
                        "Ultra-lightweight Linux web admin console by Red Hat for CPU, storage, systemd & web terminal.",
                    ),
                ),
                (
                    "OpenMediaVault (OMV)",
                    "Port 80 • NAS Stabil",
                    tr(
                        lang,
                        "Solusi NAS khusus berbagi file SMB/NFS, RAID & manajemen harddisk USB eksternal di STB 24/7.",
                        "Dedicated NAS solution for 24/7 SMB/NFS file sharing & external USB drive management.",
                    ),
                ),
                (
                    "Docker + Portainer / AdGuard Home",
                    "Minimalist • Fleksibel",
                    tr(
                        lang,
                        "Tanpa overhead desktop — ideal untuk STB RAM 1–2 GB sebagai DNS pemblokir iklan seluruh rumah & server bot.",
                        "Zero desktop overhead — ideal for 1–2 GB RAM STBs running whole-home DNS ad-blocking & containers.",
                    ),
                ),
            ];
            for (name, spec, desc) in stacks {
                subtle_card_frame(c).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(name).size(12.2).strong().color(c.text));
                        badge(ui, spec, c.blue, c.blue_bg);
                    });
                    ui.label(RichText::new(desc).size(11.1).color(c.text_secondary));
                });
                ui.add_space(4.0);
            }
        });

        card_frame(c).show(&mut cols[1], |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                tool_icon(ui, ToolIconKind::Bolt, 24.0, c.amber, c.amber_bg, true);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Troubleshooting Cepat Flashing STB",
                        "STB Flashing Troubleshooting",
                    ))
                    .size(13.8)
                    .strong()
                    .color(c.text),
                );
            });
            ui.add_space(6.0);
            let faqs = [
                (
                    tr(
                        lang,
                        "STB tetap masuk Android (tidak boot ke Armbian)?",
                        "STB keeps booting into stock Android?",
                    ),
                    tr(
                        lang,
                        "Multiboot belum aktif. Sambungkan ADB lalu jalankan `adb reboot update`, atau cabut adaptor → tekan & tahan tombol Reset di dalam lubang AV dengan tusuk gigi → colok adaptor → lepas setelah 6–8 detik.",
                        "Multiboot isn't armed yet. Run `adb reboot update` over ADB, or unplug power → hold the AV-port Reset switch → plug power → release after 6–8 seconds.",
                    ),
                ),
                (
                    tr(
                        lang,
                        "Layar HDMI hitam / No Signal saat boot pertama?",
                        "HDMI black screen / No Signal on first boot?",
                    ),
                    tr(
                        lang,
                        "Periksa kecocokan DTB di `uEnv.txt` (`meson-gxl-s905x-p212.dtb` untuk HG680-P/B860H S905X). Banyak build server berjalan headless — cek daftar DHCP router karena SSH sering kali sudah aktif di LAN!",
                        "Verify the DTB path in `uEnv.txt` (`meson-gxl-s905x-p212.dtb` for HG680-P/B860H S905X). Server builds often boot headless — check your router DHCP table as SSH may already be online!",
                    ),
                ),
                (
                    tr(
                        lang,
                        "Debloat Android TV bawaan STB tanpa flash Linux?",
                        "Want to debloat stock Android TV on STB without flashing?",
                    ),
                    tr(
                        lang,
                        "Bisa! Aktifkan USB/Network Debugging di STB Android TV, sambungkan via Wi-Fi ADB (`IP_STB:5555`), lalu gunakan tab Presets & Tools seperti biasa.",
                        "Yes! Enable USB/Network Debugging on your Android TV box, connect via Wi-Fi ADB (`<STB_IP>:5555`), and use Presets & Tools directly.",
                    ),
                ),
            ];
            render_faq_list(ui, c, &faqs);
            ui.add_space(4.0);
            if ui
                .button(tr(
                    lang,
                    "Hubungkan STB Android via Wi-Fi ADB",
                    "Connect Android STB via Wi-Fi ADB",
                ))
                .clicked()
            {
                actions.open_wireless = true;
            }
        });
    });
}

// ============================================================================
// TRACK 3: PANDUAN DEBLOAT CAR HEAD UNIT
// ============================================================================

fn render_track_car_head_unit(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    actions: &mut HelpActions,
) {
    // 3A. Prominent Car Head Unit Critical Shield Banner
    Frame::new()
        .fill(c.green_bg)
        .stroke(Stroke::new(1.2, c.green_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                tool_icon(ui, ToolIconKind::ShieldCheck, 32.0, c.green, c.bg_card, true);
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Car Head Unit Critical Shield Aktif Otomatis",
                                "Car Head Unit Critical Shield Automatically Active",
                            ))
                            .size(14.5)
                            .strong()
                            .color(c.text),
                        );
                        badge(ui, "NON-ROOT", c.green, c.bg_card);
                        badge(
                            ui,
                            tr(lang, "9 MODUL MOBIL TERKUNCI", "9 VEHICLE MODULES LOCKED"),
                            c.blue,
                            c.bg_card,
                        );
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "ColkeApp otomatis MENGUNCI (Critical) seluruh fungsi vital kendaraan agar tidak pernah terhapus: Apple CarPlay & Android Auto (ZLink / CarLink / TLink / SpeedPlay / WebLink / Gearhead), GPS & Peta Offline (Maps / Waze / iGO), Bluetooth Hands-Free & Audio Streaming, Radio FM, Kontrol Kemudi (SWC) & CANBUS/MCU, Kamera Mundur / 360 AVM, DSP Equalizer, Dual USB, dan Output Video.",
                            "ColkeApp automatically LOCKS (Critical) every essential vehicle module against removal: Apple CarPlay & Android Auto (ZLink / CarLink / TLink / SpeedPlay / WebLink / Gearhead), GPS & Offline Maps, Bluetooth Hands-Free & Audio Streaming, FM Radio, Steering Wheel Controls (SWC) & CANBUS/MCU, Reverse / 360 AVM Camera, DSP/EQ, Dual USB, and Video Output.",
                        ))
                        .size(11.4)
                        .color(c.text),
                    );
                });
            });
        });

    ui.add_space(12.0);

    // 3B. Two Connection Methods inside the Car (Wi-Fi Hotspot vs Dual USB OTG)
    card_frame(c).show(ui, |ui| {
        ui.label(
            RichText::new(tr(
                lang,
                "A. Cara Menghubungkan Car Head Unit ke ColkeApp",
                "A. How to Connect Your Car Head Unit to ColkeApp",
            ))
            .size(14.5)
            .strong()
            .color(c.text),
        );
        ui.add_space(8.0);
        render_car_head_unit_connection_cards(ui, c, lang, &mut actions.open_wireless);
    });

    ui.add_space(12.0);

    // 3C. 4-Step Car Head Unit Debloat Workflow
    card_frame(c).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(
                    lang,
                    "B. Alur Debloat Car Head Unit dalam 4 Langkah Aman",
                    "B. Safe 4-Step Car Head Unit Debloat Workflow",
                ))
                .size(14.5)
                .strong()
                .color(c.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button(tr(lang, "Buka Tab Tools ->", "Open Tools ->"))
                    .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::Tools);
                }
                if primary_button(
                    ui,
                    c,
                    tr(lang, "Buka Preset Car HU ->", "Open Car HU Presets ->"),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    actions.goto_tab = Some(ActiveTab::Presets);
                }
            });
        });

        ui.add_space(8.0);
        let flow = [
            (
                "1",
                tr(lang, "Hubungkan di Mobil", "Connect In-Car"),
                tr(
                    lang,
                    "Gunakan Hotspot HP + Wi-Fi ADB (tanpa bongkar dasbor) atau port USB OTG (ubah USB Mode ke Device), lalu tekan Allow pada pop-up RSA di layar 9\"/10\".",
                    "Use a phone hotspot + Wi-Fi ADB (no dash removal) or OTG USB port (USB Mode = Device), then tap Allow on the 9\"/10\" screen.",
                ),
            ),
            (
                "2",
                tr(lang, "Cek Deteksi & Perisai", "Verify Detection & Shield"),
                tr(
                    lang,
                    "Panel kiri otomatis menampilkan frame 9\"/10\" Head Unit (lengkap dengan tombol sentuh kapasitif ⏻ ⌂ ◀ + −). Pastikan CarPlay, AA, Radio FM & SWC bertanda LOCKED.",
                    "Left stage switches to the 9\"/10\" Head Unit chassis (with live capacitive keys ⏻ ⌂ ◀ + −). Confirm CarPlay, AA, FM & SWC are LOCKED.",
                ),
            ),
            (
                "3",
                tr(lang, "Jalankan Preset Car HU", "Run Car HU Preset"),
                tr(
                    lang,
                    "Pilih preset 'Car Head Unit Safe Clean' untuk membersihkan app store China (QQ/Baidu/Amap), iklan, & aplikasi demo agar cold-boot lebih cepat dan RAM 8GB makin lega.",
                    "Run 'Car Head Unit Safe Clean' to clear Chinese app stores, ads & demo bloat for faster cold boot and freer RAM.",
                ),
            ),
            (
                "4",
                tr(lang, "Uji Fitur Mobil & Boost", "Verify Vehicle & Boost"),
                tr(
                    lang,
                    "Tes CarPlay/Android Auto, Radio FM, Bluetooth, tombol kemudi & kamera mundur. Pakai Tools (Animation 0.5x + Trim Cache). Jika pakai USB, kembalikan USB Mode ke Host!",
                    "Test CarPlay/Android Auto, FM Radio, Bluetooth, SWC & reverse cam. Use Tools (0.5x animation + Cache Trim). If wired, revert USB Mode to Host!",
                ),
            ),
        ];
        render_four_step_cards(ui, c, &flow);
    });

    ui.add_space(12.0);

    // 3D. Car Head Unit Specific FAQ
    card_frame(c).show(ui, |ui| {
        ui.horizontal(|ui| {
            tool_icon(ui, ToolIconKind::InfoSpark, 24.0, c.amber, c.amber_bg, true);
            ui.label(
                RichText::new(tr(
                    lang,
                    "Tips Penting & FAQ Khusus Car Head Unit",
                    "Car Head Unit Pro Tips & FAQ",
                ))
                .size(13.8)
                .strong()
                .color(c.text),
            );
        });
        ui.add_space(6.0);
        ui.columns(3, |cols| {
            let tips = [
                (
                    tr(
                        lang,
                        "Wajib Kembalikan USB Mode ke Host",
                        "Always Restore USB Mode to Host",
                    ),
                    tr(
                        lang,
                        "Jika tadi Anda mengubah 'USB Mode' menjadi `Device` demi koneksi kabel USB ganda, pastikan mengembalikannya ke `Host` setelah selesai agar flashdisk musik & wired CarPlay kembali bekerja normal.",
                        "If you switched 'USB Mode' to `Device` for wired USB setup, switch it back to `Host` afterwards so USB drives and wired CarPlay work normally.",
                    ),
                ),
                (
                    tr(
                        lang,
                        "Kontrol Layar & Tombol Kapasitif",
                        "Live Remote & Capacitive Keys",
                    ),
                    tr(
                        lang,
                        "Saat terhubung via Wi-Fi di kursi penumpang/garasi, aktifkan mode 'Live Remote' atau klik tombol ⏻ / ⌂ / ◀ / + / − di sisi kiri frame Head Unit untuk menavigasi menu dari laptop.",
                        "While connected over Wi-Fi, enable 'Live Remote' or click the ⏻ / ⌂ / ◀ / + / − capacitive keys on the left Head Unit frame to control it from your laptop.",
                    ),
                ),
                (
                    tr(
                        lang,
                        "Aman untuk Garansi & 1-Click Restore",
                        "Warranty-Safe & 1-Click Restore",
                    ),
                    tr(
                        lang,
                        "Debloat hanya menonaktifkan/menghapus paket di profil user 0 tanpa root atau modifikasi firmware MCU. Semua aplikasi yang dihapus tercatat di History dan dapat dipulihkan 1 klik kapan saja.",
                        "Debloating operates strictly on user 0 with no root or MCU firmware edits. Every removed app is logged in History for instant 1-click restore.",
                    ),
                ),
            ];
            for (idx, (title, body)) in tips.into_iter().enumerate() {
                subtle_card_frame(c).show(&mut cols[idx], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(96.0);
                    ui.label(RichText::new(title).size(12.0).strong().color(c.text));
                    ui.add_space(3.0);
                    ui.label(RichText::new(body).size(11.1).color(c.text_secondary));
                });
            }
        });
    });
}

// ============================================================================
// SHARED MODULAR HELPERS
// ============================================================================

fn render_four_step_cards(ui: &mut Ui, c: &ThemeColors, items: &[(&str, &str, &str); 4]) {
    ui.columns(4, |cols| {
        for (i, (num, title, desc)) in items.iter().enumerate() {
            subtle_card_frame(c).show(&mut cols[i], |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(114.0);
                ui.horizontal_wrapped(|ui| {
                    badge(ui, num, c.btn_on_solid, c.accent_btn);
                    ui.label(RichText::new(*title).size(12.3).strong().color(c.text));
                });
                ui.add_space(5.0);
                ui.label(RichText::new(*desc).size(11.2).color(c.text_secondary));
            });
        }
    });
}

fn render_faq_list(ui: &mut Ui, c: &ThemeColors, faqs: &[(&str, &str)]) {
    for (idx, (q, a)) in faqs.iter().enumerate() {
        subtle_card_frame(c).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(RichText::new(*q).size(11.9).strong().color(c.text));
            ui.add_space(2.0);
            ui.label(RichText::new(*a).size(11.1).color(c.text_secondary));
        });
        if idx + 1 < faqs.len() {
            ui.add_space(5.0);
        }
    }
}

fn render_car_head_unit_connection_cards(
    ui: &mut Ui,
    c: &ThemeColors,
    lang: Language,
    trigger_open_wireless: &mut bool,
) {
    ui.columns(2, |cols| {
        // Path A: Wi-Fi ADB (Recommended in car!)
        Frame::new()
            .fill(c.bg_card_alt)
            .stroke(Stroke::new(1.2, c.green_border))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(12))
            .show(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        tr(lang, "CARA 1 · PALING MUDAH", "METHOD 1 · EASIEST"),
                        c.green,
                        c.green_bg,
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Wi-Fi ADB via Hotspot HP (Tanpa Bongkar)",
                            "Wi-Fi ADB via Phone Hotspot (No Removal)",
                        ))
                        .size(12.8)
                        .strong()
                        .color(c.text),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Cocok untuk Pioneer Android 14 (9\"/10\" 8GB/128GB), FYT UIS7862, TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, dll.:\n\n\
                         1. Nyalakan Hotspot HP (atau Wi-Fi garasi), lalu sambungkan Laptop/Mac DAN Car Head Unit ke Wi-Fi yang sama.\n\
                         2. Di Head Unit Android 14: Settings → System → About Device → ketuk 'Build Number' 7x.\n\
                            (Bila tersembunyi di Factory Settings, PIN pabrik umum: `8888`, `3368`, `123456`, `1617`, atau `0000`.)\n\
                         3. Masuk Developer Options → nyalakan 'USB Debugging' dan 'Wireless Debugging' (atau 'ADB over Network').\n\
                         4. Klik tombol di bawah → masukkan IP:Port & Pairing Code (Android 14) atau langsung `IP_HEAD_UNIT:5555` lalu Connect.",
                        "Works on Pioneer Android 14 (9\"/10\" 8GB/128GB), FYT UIS7862, TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, etc.:\n\n\
                         1. Enable your phone hotspot (or garage Wi-Fi) and connect BOTH your laptop and Car Head Unit to it.\n\
                         2. On Android 14 Head Unit: Settings → System → About Device → tap 'Build Number' 7 times.\n\
                            (If hidden in Factory Settings, common PINs are `8888`, `3368`, `123456`, `1617`, or `0000`.)\n\
                         3. Open Developer Options → enable 'USB Debugging' & 'Wireless Debugging' (or 'ADB over Network').\n\
                         4. Click below → pair with IP:Port + Pairing Code (Android 14) or connect directly to `<HEAD_UNIT_IP>:5555`.",
                    ))
                    .size(11.4)
                    .color(c.text_secondary),
                );
                ui.add_space(8.0);
                if primary_button(
                    ui,
                    c,
                    tr(lang, "Buka Wi-Fi ADB untuk Head Unit", "Open Wi-Fi ADB for Head Unit"),
                    true,
                    c.accent_btn,
                )
                .clicked()
                {
                    *trigger_open_wireless = true;
                }
            });

        // Path B: Dual USB Cable
        Frame::new()
            .fill(c.bg_card_alt)
            .stroke(Stroke::new(1.0, c.border))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(Margin::same(12))
            .show(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    badge(
                        ui,
                        tr(lang, "CARA 2 · KABEL USB GANDA", "METHOD 2 · DUAL USB CABLE"),
                        c.blue,
                        c.blue_bg,
                    );
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Koneksi Kabel USB (Port OTG / Data 4-Pin)",
                            "USB Cable Connection (4-Pin OTG / Data Port)",
                        ))
                        .size(12.8)
                        .strong()
                        .color(c.text),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Pada Head Unit dengan antarmuka USB ganda (2 kabel USB di laci dasbor):\n\n\
                         1. Gunakan kabel data USB-A to USB-A (atau USB-A to USB-C untuk laptop modern).\n\
                         2. Colokkan ke port USB CarPlay / OTG Data (umumnya kabel 4-pin). Bila tidak terbaca di USB 1, pindahkan ke USB 2.\n\
                         3. Buka Car Settings / Factory Settings → cari 'USB Mode' / 'USB Protocol' → ubah dari `Host` ke `Device` (atau `ADB`).\n\
                         4. Aktifkan 'USB Debugging' lalu tekan 'Allow / Izinkan' pada pop-up RSA di layar 9\"/10\".\n\
                         5. Selesai debloat, WAJIB kembalikan 'USB Mode' ke `Host` agar flashdisk musik & wired CarPlay kembali normal!",
                        "On Head Units with dual USB ports (2 cables in the glovebox):\n\n\
                         1. Use a USB-A to USB-A data cable (or USB-A to USB-C for modern laptops).\n\
                         2. Plug into the CarPlay / OTG Data USB port (typically the 4-pin cable). If undetected on USB 1, try USB 2.\n\
                         3. Open Car Settings / Factory Settings → locate 'USB Mode' / 'USB Protocol' → switch `Host` to `Device` (or `ADB`).\n\
                         4. Enable 'USB Debugging' and tap 'Allow' on the 9\"/10\" Head Unit RSA dialog.\n\
                         5. After debloating, ALWAYS switch 'USB Mode' back to `Host` so USB drives & wired CarPlay work normally!",
                    ))
                    .size(11.4)
                    .color(c.text_secondary),
                );
            });
    });
}

fn render_phone_brand_guide(ui: &mut Ui, c: &ThemeColors, lang: Language, brand: UsbGuideBrand) {
    let (steps_id, steps_en, tip_id, tip_en): (&[&str], &[&str], &str, &str) = match brand {
        UsbGuideBrand::Xiaomi => (
            &[
                "1. Buka Pengaturan (Settings) → Tentang Ponsel / Tablet (About Phone / Tablet).",
                "2. Ketuk 'Versi OS' (HyperOS / MIUI Version) 7 kali hingga muncul 'Anda sekarang pengembang'.",
                "3. Kembali ke Pengaturan → Setelan Tambahan (Additional Settings) → Opsi Pengembang (Developer Options).",
                "4. Aktifkan 'Debugging USB' (tunggu hitung mundur peringatan lalu tekan OK).",
                "5. Colok kabel data USB ke komputer → ubah mode USB ke 'Transfer File (MTP)' → tekan 'Izinkan' pada pop-up RSA.",
            ],
            &[
                "1. Open Settings → About Phone / Tablet.",
                "2. Tap 'OS Version' (HyperOS / MIUI Version) 7 times until Developer Options is unlocked.",
                "3. Go to Settings → Additional Settings → Developer Options.",
                "4. Enable 'USB Debugging' (accept the safety countdown prompt).",
                "5. Connect a USB data cable → switch mode to 'File Transfer (MTP)' → tap 'Allow' on the RSA prompt.",
            ],
            "Tips Xiaomi/Redmi Pad (HyperOS): Debloat standar tidak perlu login Mi Account. Paket kritis (SecurityCenter, FindDevice, PackageInstaller) otomatis dikunci aman.",
            "Xiaomi/Redmi Pad (HyperOS) tip: Standard debloating needs no Mi Account. Critical packages (SecurityCenter, FindDevice, PackageInstaller) are hard-locked.",
        ),
        UsbGuideBrand::Samsung => (
            &[
                "1. Buka Pengaturan (Settings) → Tentang Ponsel / Tablet → Informasi Perangkat Lunak.",
                "2. Ketuk 'Nomor Versi / Build Number' 7 kali lalu masukkan PIN/pola layar.",
                "3. Kembali ke halaman Pengaturan paling bawah → buka Pilihan Pengembang (Developer Options).",
                "4. Aktifkan 'Debugging USB' (USB Debugging) lalu tekan OK.",
                "5. Colok kabel USB ke PC/Mac → centang 'Selalu izinkan' lalu tekan 'Izinkan / Allow' di layar.",
            ],
            &[
                "1. Open Settings → About Phone / Tablet → Software Information.",
                "2. Tap 'Build Number' 7 times and confirm your lock screen PIN.",
                "3. Return to the bottom of Settings → Developer Options.",
                "4. Toggle 'USB Debugging' ON and confirm.",
                "5. Connect USB → check 'Always allow' and tap 'Allow' on screen.",
            ],
            "Tips Samsung Galaxy / Tab: Secure Folder & Knox tetap aman 100%. Pengguna Windows yang perangkatnya belum muncul silakan pasang Samsung USB Driver resmi.",
            "Samsung Galaxy / Tab tip: Secure Folder & Knox remain 100% intact. Windows users who don't see their device should install the official Samsung USB Driver.",
        ),
        UsbGuideBrand::OppoRealme => (
            &[
                "1. Buka Pengaturan → Tentang Perangkat (About Device) → Versi (Version).",
                "2. Ketuk 'Nomor Kompilasi / Build Number' 7 kali.",
                "3. Kembali ke Pengaturan → Pengaturan Sistem (System Settings) → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB' dan (bila ada) 'Nonaktifkan Pemantauan Izin' (Disable Permission Monitoring).",
                "5. Colok kabel USB → pilih 'Transfer File / Android Auto' → tekan 'Izinkan' pada dialog RSA.",
            ],
            &[
                "1. Open Settings → About Device → Version.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System Settings → Developer Options.",
                "4. Enable 'USB Debugging' and (if shown) 'Disable Permission Monitoring'.",
                "5. Plug USB → choose 'File Transfer / Android Auto' → approve the RSA prompt.",
            ],
            "Tips OPPO / Realme / OnePlus: Selalu ubah mode USB ke 'Transfer File', bukan 'Hanya Isi Daya'.",
            "OPPO / Realme / OnePlus tip: Always switch USB mode to 'File Transfer', never 'Charge Only'.",
        ),
        UsbGuideBrand::VivoIqoo => (
            &[
                "1. Buka Pengaturan → Tentang Ponsel → Informasi Perangkat Lunak.",
                "2. Ketuk 'Nomor Versi / Build Number' 7 kali.",
                "3. Kembali ke Pengaturan → Sistem → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB' dan 'Debugging USB (Pengaturan Keamanan)' bila tersedia.",
                "5. Colok kabel USB → ubah ke 'Transfer File' → tekan 'Izinkan' di layar.",
            ],
            &[
                "1. Open Settings → About Phone → Software Information.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System → Developer Options.",
                "4. Enable 'USB Debugging' (and 'USB Debugging Security Settings' if present).",
                "5. Connect USB → switch to 'File Transfer' → tap 'Allow'.",
            ],
            "Tips Vivo / iQOO: Jika pop-up RSA tidak muncul, matikan lalu nyalakan ulang sakelar Debugging USB saat kabel terpasang.",
            "Vivo / iQOO tip: If the RSA prompt doesn't appear, toggle USB Debugging off and back on while plugged in.",
        ),
        UsbGuideBrand::InfinixTecno => (
            &[
                "1. Buka Pengaturan → Ponsel Saya (My Phone).",
                "2. Ketuk 'Nomor Bentukan / Build Number' 7 kali hingga aktif.",
                "3. Kembali ke Pengaturan → Sistem (System) → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB'.",
                "5. Gunakan kabel USB data → pilih 'Transfer File' → klik 'Izinkan'.",
            ],
            &[
                "1. Open Settings → My Phone.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System → Developer Options.",
                "4. Turn ON 'USB Debugging'.",
                "5. Use a data USB cable → pick 'File Transfer' → tap 'Allow'.",
            ],
            "Tips Infinix / Tecno / Itel: Setelah terhubung, pilih preset 'Transsion Safe Clean' untuk membasmi game auto-install dari Palm Store / AHA Games.",
            "Transsion tip: Once connected, select 'Transsion Safe Clean' to remove Palm Store / AHA Games auto-installers.",
        ),
        UsbGuideBrand::PixelStock | UsbGuideBrand::CarHeadUnit => (
            &[
                "1. Buka Settings → About Phone / About Tablet.",
                "2. Ketuk 'Build Number' 7 kali lalu konfirmasi PIN layar.",
                "3. Buka Settings → System → Developer Options.",
                "4. Aktifkan 'USB Debugging'.",
                "5. Colok kabel USB data → tekan 'Allow' pada dialog 'Allow USB debugging?'.",
            ],
            &[
                "1. Open Settings → About Phone / About Tablet.",
                "2. Tap 'Build Number' 7 times and confirm your PIN.",
                "3. Go to Settings → System → Developer Options.",
                "4. Enable 'USB Debugging'.",
                "5. Connect USB → tap 'Allow' on the prompt.",
            ],
            "Tips Android Tablet & Stock Android 11+: Anda juga dapat terhubung tanpa kabel lewat Wi-Fi ADB, dan panel kiri ColkeApp otomatis menyesuaikan frame Tablet (Landscape/Portrait).",
            "Android Tablet & Stock 11+ tip: You can connect cable-free via Wi-Fi ADB, and ColkeApp's left stage automatically adapts to a Landscape/Portrait Tablet frame.",
        ),
    };

    let steps = if lang == Language::Id {
        steps_id
    } else {
        steps_en
    };
    let tip = if lang == Language::Id { tip_id } else { tip_en };

    Frame::new()
        .fill(c.bg_card_alt)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for step in steps {
                ui.label(RichText::new(*step).size(12.0).color(c.text));
                ui.add_space(3.0);
            }
            ui.add_space(5.0);
            Frame::new()
                .fill(c.blue_bg)
                .stroke(Stroke::new(1.0, c.border_strong))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(tip).size(11.3).color(c.text));
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_guide_track_maps_all_device_form_factors() {
        assert_eq!(
            HelpGuideTrack::from_form_factor(DeviceFormFactor::Phone),
            HelpGuideTrack::PhoneTablet
        );
        assert_eq!(
            HelpGuideTrack::from_form_factor(DeviceFormFactor::Tablet),
            HelpGuideTrack::PhoneTablet
        );
        assert_eq!(
            HelpGuideTrack::from_form_factor(DeviceFormFactor::Stb),
            HelpGuideTrack::StbFlashing
        );
        assert_eq!(
            HelpGuideTrack::from_form_factor(DeviceFormFactor::CarHeadUnit),
            HelpGuideTrack::CarHeadUnit
        );
    }
}
