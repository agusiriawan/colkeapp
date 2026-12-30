use crate::app::{ActiveTab, ColkeApp, UsbGuideBrand};
use crate::i18n::{Language, tr};
use crate::models::AdbConnectionState;
use crate::ui::{
    ThemeColors, ToolIconKind, badge, card_frame, primary_button, section_kicker, status_dot,
    subtle_card_frame, tool_icon,
};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};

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

    let mut trigger_download_adb = false;
    let mut trigger_open_wireless = false;
    let mut trigger_rescan = false;
    let mut trigger_goto_presets = false;
    let mut trigger_toggle_dry_run = false;

    ScrollArea::vertical()
        .id_salt("help_panduan_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1. HEADER BAR
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    section_kicker(
                        ui,
                        &c,
                        "HELP / PANDUAN",
                        tr(
                            lang,
                            "Panduan Lengkap Menyiapkan HP Android & Car Head Unit untuk ColkeApp",
                            "Step-by-Step Setup Guide for Android Phones & Car Head Units",
                        ),
                        c.green,
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        tool_icon(ui, ToolIconKind::InfoSpark, 28.0, c.green, c.green_bg, true);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Cara Menyiapkan Perangkat & Memulai Debloat dengan Aman",
                                "How to Prepare Your Device & Debloat Safely",
                            ))
                            .size(19.5)
                            .strong()
                            .color(c.text),
                        );
                        badge(ui, "NON-ROOT", c.green, c.green_bg);
                        badge(ui, "HP & CAR HEAD UNIT", c.blue, c.blue_bg);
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
                        trigger_open_wireless = true;
                    }
                    if ui
                        .add_enabled(
                            !busy,
                            egui::Button::new(tr(lang, "Scan Ulang Perangkat", "Rescan Devices")),
                        )
                        .clicked()
                    {
                        trigger_rescan = true;
                    }
                });
            });

            ui.add_space(12.0);

            // 2. LIVE READINESS CHECKLIST (3 CARDS)
            ui.columns(3, |cols| {
                // Card 1: ADB Engine on PC/Mac
                card_frame(&c).show(&mut cols[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(112.0);
                    ui.horizontal(|ui| {
                        status_dot(ui, if adb_ready { c.green } else { c.red }, 5.0);
                        ui.label(
                            RichText::new(tr(lang, "1. ADB DI KOMPUTER", "1. ADB ON COMPUTER"))
                                .size(11.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if adb_ready {
                                badge(ui, "SIAP", c.green, c.green_bg);
                            } else {
                                badge(ui, "PERLU INSTALL", c.red, c.red_bg);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&app.adb_version_text)
                            .monospace()
                            .size(11.2)
                            .color(c.text),
                    );
                    ui.add_space(4.0);
                    if adb_ready {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Komputer sudah siap berkomunikasi dengan HP atau Car Head Unit Android.",
                                "Your computer is ready to communicate with Android phones or Car Head Units.",
                            ))
                            .size(11.2)
                            .color(c.text_secondary),
                        );
                    } else if primary_button(
                        ui,
                        &c,
                        tr(lang, "Install ADB Resmi Google", "Install Official Google ADB"),
                        !app.is_busy(),
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        trigger_download_adb = true;
                    }
                });

                // Card 2: Device Connection Status
                card_frame(&c).show(&mut cols[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(112.0);
                    let (dot_col, status_lbl, status_bg, msg) = match &conn_state {
                        Some(AdbConnectionState::Device) => (
                            c.green,
                            tr(lang, "TERHUBUNG", "CONNECTED"),
                            c.green_bg,
                            tr(
                                lang,
                                "Perangkat sudah terotorisasi! Anda bisa langsung buka tab Presets untuk mulai debloat aman.",
                                "Device authorized! Open the Presets tab to start safe debloating.",
                            ),
                        ),
                        Some(AdbConnectionState::Unauthorized) => (
                            c.amber,
                            "UNAUTHORIZED",
                            c.amber_bg,
                            tr(
                                lang,
                                "Lihat layar HP / Head Unit Anda → centang 'Always allow' lalu tekan ALLOW / IZINKAN.",
                                "Check your phone / Head Unit screen → check 'Always allow' and tap ALLOW.",
                            ),
                        ),
                        _ => (
                            c.amber,
                            tr(lang, "MENUNGGU", "WAITING"),
                            c.amber_bg,
                            tr(
                                lang,
                                "Ikuti panduan merek di bawah untuk menyalakan USB Debugging atau sambungkan lewat Wi-Fi ADB.",
                                "Follow your device brand guide below to enable USB Debugging or connect via Wi-Fi ADB.",
                            ),
                        ),
                    };
                    ui.horizontal(|ui| {
                        status_dot(ui, dot_col, 5.0);
                        ui.label(
                            RichText::new(tr(lang, "2. KONEKSI PERANGKAT", "2. DEVICE CONNECTION"))
                                .size(11.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            badge(ui, status_lbl, dot_col, status_bg);
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(msg).size(11.4).color(c.text_secondary));
                    if matches!(conn_state, Some(AdbConnectionState::Device)) {
                        ui.add_space(4.0);
                        if ui
                            .button(tr(lang, "Buka Tab Presets ->", "Open Presets Tab ->"))
                            .clicked()
                        {
                            trigger_goto_presets = true;
                        }
                    }
                });

                // Card 3: Safety & Dry-Run Mode
                card_frame(&c).show(&mut cols[2], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.set_min_height(112.0);
                    ui.horizontal(|ui| {
                        status_dot(ui, c.green, 5.0);
                        ui.label(
                            RichText::new(tr(lang, "3. KEAMANAN & BACKUP", "3. SAFETY & BACKUP"))
                                .size(11.0)
                                .strong()
                                .color(c.muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if app.dry_run {
                                badge(ui, "DRY RUN AKTIF", c.blue, c.blue_bg);
                            } else {
                                badge(ui, "AUTO-BACKUP ON", c.green, c.green_bg);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "100% tanpa root & tanpa unlock bootloader. Ragu saat pertama coba? Aktifkan Dry Run untuk simulasi tanpa mengubah perangkat.",
                            "100% root-free & no bootloader unlock. Nervous on your first try? Enable Dry Run to simulate safely.",
                        ))
                        .size(11.3)
                        .color(c.text_secondary),
                    );
                    ui.add_space(4.0);
                    if ui
                        .small_button(if app.dry_run {
                            tr(lang, "Matikan Mode Dry Run", "Disable Dry Run Mode")
                        } else {
                            tr(lang, "Coba Mode Simulasi (Dry Run)", "Try Safe Dry Run Mode")
                        })
                        .clicked()
                    {
                        trigger_toggle_dry_run = true;
                    }
                });
            });

            ui.add_space(14.0);

            // 3. INTERACTIVE DEVICE SETUP GUIDE BY BRAND / TYPE (INCLUDING CAR HEAD UNIT!)
            card_frame(&c).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    tool_icon(ui, ToolIconKind::Smartphone, 30.0, c.accent, c.green_bg, true);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Langkah Menyiapkan Perangkat Berdasarkan Merek / Jenis",
                                "Device Preparation Steps by Brand / Type",
                            ))
                            .size(15.0)
                            .strong()
                            .color(c.text),
                        );
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Pilih merek HP Anda atau pilih 'Car Head Unit' untuk Android Head Unit mobil (Pioneer, FYT, TS10/TS18, dll.).",
                                "Choose your phone brand or select 'Car Head Unit' for in-car Android Head Units (Pioneer, FYT, TS10/TS18, etc.).",
                            ))
                            .size(11.8)
                            .color(c.text_secondary),
                        );
                    });
                });

                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    for b in [
                        UsbGuideBrand::CarHeadUnit,
                        UsbGuideBrand::Xiaomi,
                        UsbGuideBrand::Samsung,
                        UsbGuideBrand::OppoRealme,
                        UsbGuideBrand::VivoIqoo,
                        UsbGuideBrand::InfinixTecno,
                        UsbGuideBrand::PixelStock,
                    ] {
                        let active = app.usb_guide_brand == b;
                        let lbl = if b == UsbGuideBrand::CarHeadUnit {
                            tr(
                                lang,
                                "Car Head Unit (Pioneer / Android HU)",
                                "Car Head Unit (Pioneer / Android HU)",
                            )
                        } else {
                            b.label()
                        };
                        let btn = egui::Button::new(
                            RichText::new(lbl)
                                .size(12.2)
                                .strong()
                                .color(if active { c.btn_on_solid } else { c.text }),
                        )
                        .fill(if active { c.accent_btn } else { c.bg_card_alt })
                        .stroke(Stroke::new(
                            1.0,
                            if active { c.accent_btn } else { c.border },
                        ))
                        .corner_radius(CornerRadius::same(7));
                        if ui.add(btn).clicked() {
                            app.usb_guide_brand = b;
                        }
                    }
                });

                ui.add_space(10.0);

                if app.usb_guide_brand == UsbGuideBrand::CarHeadUnit {
                    render_car_head_unit_guide(ui, &c, lang, &mut trigger_open_wireless);
                } else {
                    render_phone_brand_guide(ui, &c, lang, app.usb_guide_brand);
                }
            });

            ui.add_space(14.0);

            // 4. 4-STEP QUICK WORKFLOW (SO BEGINNERS NEVER GET LOST)
            card_frame(&c).show(ui, |ui| {
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Alur Pemakaian ColkeApp dalam 4 Langkah Mudah",
                        "4-Step ColkeApp Quick Workflow",
                    ))
                    .size(14.5)
                    .strong()
                    .color(c.text),
                );
                ui.add_space(8.0);
                ui.columns(4, |cols| {
                    let flow = [
                        (
                            "1",
                            tr(lang, "Sambungkan Perangkat", "Connect Device"),
                            tr(
                                lang,
                                "Colok kabel USB data (Transfer File) atau pakai Wi-Fi ADB (paling mudah untuk Head Unit mobil), lalu klik Allow di layar perangkat.",
                                "Plug USB data cable (File Transfer) or use Wi-Fi ADB (easiest for Car Head Units), then tap Allow on screen.",
                            ),
                        ),
                        (
                            "2",
                            tr(lang, "Cek Status di Tab Device", "Verify on Device Tab"),
                            tr(
                                lang,
                                "Pastikan status berubah menjadi SUPPORTED. ColkeApp otomatis mengenali merek HP / Car Head Unit dan mengaktifkan perisai keamanan.",
                                "Confirm status shows SUPPORTED. ColkeApp auto-detects your phone / Car Head Unit and activates its safety shield.",
                            ),
                        ),
                        (
                            "3",
                            tr(lang, "Pilih Preset di Tab Presets", "Pick Preset on Presets Tab"),
                            tr(
                                lang,
                                "Pilih preset sesuai perangkat (misal 'Car Head Unit Safe Clean' atau 'Xiaomi Anti-Game'). Cek daftar paket sebelum klik Eksekusi.",
                                "Choose a matching preset (e.g. 'Car Head Unit Safe Clean' or 'Xiaomi Anti-Game'). Review packages before running.",
                            ),
                        ),
                        (
                            "4",
                            tr(lang, "Bersihkan Cache / Restore", "Boost or 1-Click Restore"),
                            tr(
                                lang,
                                "Gunakan tab Tools untuk bersihkan cache & RAM. Salah hapus? Buka tab History untuk Restore 1-Klik kapan saja.",
                                "Use the Tools tab to clear cache & RAM. Removed something by mistake? Open History for 1-Click Restore anytime.",
                            ),
                        ),
                    ];
                    for (i, (num, title, desc)) in flow.into_iter().enumerate() {
                        subtle_card_frame(&c).show(&mut cols[i], |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.set_min_height(110.0);
                            ui.horizontal(|ui| {
                                badge(ui, num, c.btn_on_solid, c.accent_btn);
                                ui.label(RichText::new(title).size(12.4).strong().color(c.text));
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new(desc).size(11.3).color(c.text_secondary));
                        });
                    }
                });
            });

            ui.add_space(14.0);

            // 5. WI-FI ADB GUIDE + COMMON TROUBLESHOOTING FAQ
            ui.columns(2, |cols| {
                card_frame(&c).show(&mut cols[0], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::Bolt, 26.0, c.blue, c.blue_bg, true);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Panduan Wi-Fi ADB (Tanpa Kabel USB)",
                                "Wi-Fi ADB Guide (Cable-Free)",
                            ))
                            .size(14.0)
                            .strong()
                            .color(c.text),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Sangat cocok untuk Car Head Unit mobil (tanpa bongkar dashboard!) atau HP Android 11–16:\n\n\
                             1. Hubungkan komputer dan HP/Head Unit ke jaringan Wi-Fi atau Hotspot HP yang sama.\n\
                             2. Di Android: buka Opsi Pengembang → aktifkan 'Wireless Debugging' (Debugging Nirkabel).\n\
                             3. Ketuk tulisan 'Wireless Debugging' → pilih 'Pair device with pairing code'.\n\
                             4. Klik tombol 'Buka Wi-Fi ADB' di ColkeApp → masukkan IP:Port & 6 digit kode pairing, lalu klik Pair & Connect.\n\n\
                             Khusus Car Head Unit yang mendukung ADB TCP/IP langsung: cukup masukkan IP Head Unit + `:5555` (contoh: `192.168.43.15:5555`) di kolom Connect!",
                            "Ideal for Car Head Units (no dashboard removal!) or Android 11–16 phones:\n\n\
                             1. Connect your PC/Mac and phone/Head Unit to the same Wi-Fi or phone hotspot.\n\
                             2. On Android: Developer Options → enable 'Wireless Debugging'.\n\
                             3. Tap 'Wireless Debugging' → select 'Pair device with pairing code'.\n\
                             4. Click 'Open Wi-Fi ADB' in ColkeApp → enter IP:Port & 6-digit pairing code, then Pair & Connect.\n\n\
                             For Car Head Units supporting direct ADB TCP/IP: simply enter `<HeadUnit-IP>:5555` (e.g. `192.168.43.15:5555`) in the Connect box!",
                        ))
                        .size(11.7)
                        .color(c.text_secondary),
                    );
                    ui.add_space(8.0);
                    if primary_button(
                        ui,
                        &c,
                        tr(lang, "Buka Modal Wi-Fi ADB Sekarang", "Open Wi-Fi ADB Modal Now"),
                        true,
                        c.accent_btn,
                    )
                    .clicked()
                    {
                        trigger_open_wireless = true;
                    }
                });

                card_frame(&c).show(&mut cols[1], |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        tool_icon(ui, ToolIconKind::ShieldCheck, 26.0, c.amber, c.amber_bg, true);
                        ui.label(
                            RichText::new(tr(
                                lang,
                                "Solusi Cepat Masalah yang Sering Terjadi (FAQ)",
                                "Quick Troubleshooting FAQ",
                            ))
                            .size(14.0)
                            .strong()
                            .color(c.text),
                        );
                    });
                    ui.add_space(6.0);
                    let faqs = [
                        (
                            tr(
                                lang,
                                "Perangkat tidak muncul saat dicolok USB?",
                                "Device not detected over USB?",
                            ),
                            tr(
                                lang,
                                "• Pastikan kabel mendukung transfer data (bukan kabel charger saja).\n• Ubah notifikasi USB dari 'Charge Only' ke 'Transfer File (MTP)'.\n• Pada Car Head Unit USB ganda, pindahkan ke port USB yang satunya (hanya 1 port yang mendukung OTG/Data).\n• Di Windows, install Google/Samsung USB Driver bila masih tidak muncul.",
                                "• Use a data-capable USB cable (not charge-only).\n• Switch USB mode from 'Charge Only' to 'File Transfer (MTP)'.\n• On dual-USB Car Head Units, try the second USB port (often only 1 port supports OTG/Data).\n• On Windows, install the official USB driver if still undetected.",
                            ),
                        ),
                        (
                            tr(
                                lang,
                                "Status muncul UNAUTHORIZED?",
                                "Status shows UNAUTHORIZED?",
                            ),
                            tr(
                                lang,
                                "Buka kunci layar perangkat lalu tekan 'Allow / Izinkan' pada pop-up RSA. Bila pop-up tidak muncul, masuk Opsi Pengembang → 'Revoke USB debugging authorizations' → cabut dan colok ulang kabel.",
                                "Unlock your device screen and tap 'Allow' on the RSA prompt. If no prompt appears, tap 'Revoke USB debugging authorizations' in Developer Options and replug.",
                            ),
                        ),
                        (
                            tr(
                                lang,
                                "Apakah aman untuk CarPlay, Android Auto, Radio FM & garansi?",
                                "Is it safe for CarPlay, Android Auto, FM Radio & warranty?",
                            ),
                            tr(
                                lang,
                                "100% aman. Debloat ADB bekerja tanpa root dan tidak membuka bootloader. Paket vital mobil (ZLink/CarLink/TLink, Android Auto, Radio FM, Bluetooth, Kontrol Setir/CANBUS, GPS, Video Out) otomatis dikunci merah (Critical) oleh ColkeApp.",
                                "100% safe. ADB debloating requires no root and keeps the bootloader locked. Vehicle essentials (CarPlay/AA, FM Radio, Bluetooth, SWC/CANBUS, GPS, Video Out) are hard-locked Critical by ColkeApp.",
                            ),
                        ),
                    ];
                    for (q, a) in faqs {
                        subtle_card_frame(&c).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new(q).size(12.0).strong().color(c.text));
                            ui.add_space(2.0);
                            ui.label(RichText::new(a).size(11.3).color(c.text_secondary));
                        });
                        ui.add_space(5.0);
                    }
                });
            });
        });

    if trigger_download_adb {
        app.trigger_download_adb();
    }
    if trigger_open_wireless {
        app.show_wireless_modal = true;
    }
    if trigger_rescan {
        app.trigger_full_refresh();
    }
    if trigger_goto_presets {
        app.active_tab = ActiveTab::Presets;
    }
    if trigger_toggle_dry_run {
        app.dry_run = !app.dry_run;
    }
}

fn render_car_head_unit_guide(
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
                    badge(ui, "CARA 1 · PALING MUDAH", c.green, c.green_bg);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Koneksi Tanpa Kabel (Wi-Fi ADB / Hotspot HP)",
                            "Cable-Free Connection (Wi-Fi ADB / Phone Hotspot)",
                        ))
                        .size(13.0)
                        .strong()
                        .color(c.text),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Cocok untuk unit Pioneer Android 14 (9\"/10\" 8GB/128GB), FYT UIS7862, TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, dll. tanpa melepas head unit dari dashboard:\n\n\
                         1. Nyalakan Hotspot HP (atau Wi-Fi garasi), lalu sambungkan Laptop/Mac DAN Car Head Unit ke Wi-Fi yang sama.\n\
                         2. Di Head Unit Android 14: buka Settings → System → About Device → ketuk 'Build Number' 7x hingga Opsi Pengembang aktif.\n\
                            (Bila tersembunyi di menu Car/Factory Settings, kode pabrik umum: `8888`, `3368`, `123456`, `1617`, atau `0000`.)\n\
                         3. Masuk Developer Options → nyalakan 'USB Debugging' dan 'Wireless Debugging' (atau 'ADB over Network').\n\
                         4. Klik tombol 'Buka Wi-Fi ADB' di bawah → masukkan IP:Port & Pairing Code (Android 14) atau langsung `IP_HEAD_UNIT:5555` lalu klik Connect.",
                        "Works on Pioneer Android 14 (9\"/10\" 8GB/128GB), FYT UIS7862, TS10/TS18, Teyes, Junsun, Nakamichi, Orca, Sansui, Mirai, etc. without removing the unit:\n\n\
                         1. Turn on your phone hotspot (or home Wi-Fi) and connect BOTH your PC/Mac and the Car Head Unit to the same Wi-Fi.\n\
                         2. On Android 14 Head Unit: Settings → System → About Device → tap 'Build Number' 7 times.\n\
                            (If hidden under Car/Factory Settings, common factory PINs are `8888`, `3368`, `123456`, `1617`, or `0000`.)\n\
                         3. Open Developer Options → enable 'USB Debugging' and 'Wireless Debugging' (or 'ADB over Network').\n\
                         4. Click 'Open Wi-Fi ADB' below → pair via IP:Port + Pairing Code (Android 14) or connect directly to `<HEAD_UNIT_IP>:5555`.",
                    ))
                    .size(11.6)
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
                    badge(ui, "CARA 2 · KABEL USB GANDA", c.blue, c.blue_bg);
                    ui.label(
                        RichText::new(tr(
                            lang,
                            "Koneksi Kabel USB (Port OTG / Data)",
                            "USB Cable Connection (OTG / Data Port)",
                        ))
                        .size(13.0)
                        .strong()
                        .color(c.text),
                    );
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "Pada Head Unit dengan antarmuka USB ganda (2 kabel USB di laci dasbor):\n\n\
                         1. Gunakan kabel data USB-A to USB-A (atau USB-A to USB-C untuk Mac/laptop modern).\n\
                         2. Colokkan ke port USB yang mendukung CarPlay / OTG Data (umumnya kabel USB 4-pin). Bila tidak terdeteksi di port USB 1, pindahkan ke port USB 2.\n\
                         3. Buka Car Settings / Factory Settings → cari 'USB Mode' / 'USB Protocol' → ubah dari `Host` ke `Device` (atau `ADB`).\n\
                         4. Aktifkan 'USB Debugging' di Developer Options, lalu tekan 'Allow / Izinkan' pada pop-up RSA di layar 9\"/10\" Head Unit.\n\
                         5. Setelah selesai debloat, kembalikan 'USB Mode' ke `Host` agar flashdisk musik & USB CarPlay kembali normal!",
                        "On Head Units with Dual USB ports (2 USB cables in the glovebox):\n\n\
                         1. Use a USB-A to USB-A data cable (or USB-A to USB-C for modern laptops).\n\
                         2. Plug into the USB port that supports CarPlay / OTG Data (typically the 4-pin USB cable). If undetected on USB 1, try USB 2.\n\
                         3. Open Car Settings / Factory Settings → locate 'USB Mode' / 'USB Protocol' → switch from `Host` to `Device` (or `ADB`).\n\
                         4. Enable 'USB Debugging' in Developer Options and approve the RSA 'Allow' dialog on the 9\"/10\" Head Unit display.\n\
                         5. After debloating, switch 'USB Mode' back to `Host` so USB drives & wired CarPlay work normally!",
                    ))
                    .size(11.6)
                    .color(c.text_secondary),
                );
            });
    });

    ui.add_space(8.0);
    // Vehicle Critical Protection Banner
    Frame::new()
        .fill(c.green_bg)
        .stroke(Stroke::new(1.0, c.green_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                badge(ui, "PERISAI KEAMANAN MOBIL AKTIF", c.green, c.bg_card);
                ui.label(
                    RichText::new(tr(
                        lang,
                        "ColkeApp otomatis MENGUNCI (Critical) seluruh fungsi inti mobil agar tidak pernah terhapus: Apple CarPlay & Android Auto (ZLink / CarLink / TLink / SpeedPlay / WebLink / Gearhead), GPS & Peta Offline (Maps / Waze / iGO), Bluetooth Hands-Free & Streaming Audio, Radio FM, Kontrol Kemudi (SWC) & CANBUS/MCU, Kamera Mundur / 360 AVM, DSP Equalizer, Dual USB, dan Output Video.",
                        "ColkeApp automatically LOCKS (Critical) all core vehicle features so they can never be removed: Apple CarPlay & Android Auto (ZLink / CarLink / TLink / SpeedPlay / WebLink / Gearhead), GPS & Offline Maps (Maps / Waze / iGO), Bluetooth Hands-Free & Audio Streaming, FM Radio, Steering Wheel Controls (SWC) & CANBUS/MCU, Reverse Cam / 360 AVM, DSP/EQ, Dual USB, and Video Output.",
                    ))
                    .size(11.5)
                    .color(c.text),
                );
            });
        });
}

fn render_phone_brand_guide(ui: &mut Ui, c: &ThemeColors, lang: Language, brand: UsbGuideBrand) {
    let (steps_id, steps_en, tip_id, tip_en): (&[&str], &[&str], &str, &str) = match brand {
        UsbGuideBrand::Xiaomi => (
            &[
                "1. Buka Pengaturan (Settings) → Tentang Ponsel (About Phone).",
                "2. Ketuk 'Versi OS' (HyperOS / MIUI Version) 7 kali hingga muncul pesan 'Anda sekarang pengembang'.",
                "3. Kembali ke Pengaturan → Setelan Tambahan (Additional Settings) → Opsi Pengembang (Developer Options).",
                "4. Aktifkan 'Debugging USB' (tunggu hitungan mundur peringatan lalu tekan OK).",
                "5. Colok kabel data USB ke komputer → ubah mode USB dari 'Hanya Mengisi Daya' menjadi 'Transfer File (MTP)' → tekan 'Izinkan' pada pop-up RSA di layar HP.",
            ],
            &[
                "1. Open Settings → About Phone.",
                "2. Tap 'OS Version' (HyperOS / MIUI Version) 7 times until Developer Options is unlocked.",
                "3. Go to Settings → Additional Settings → Developer Options.",
                "4. Enable 'USB Debugging' (accept the safety countdown prompt).",
                "5. Connect a USB data cable → switch mode from 'Charge Only' to 'File Transfer (MTP)' → tap 'Allow' on the RSA prompt.",
            ],
            "Tips Xiaomi/HyperOS: Debloat standar tidak perlu login Mi Account. Paket rawan bootloop (SecurityCenter, FindDevice, PackageInstaller) otomatis dikunci aman oleh ColkeApp.",
            "Xiaomi/HyperOS tip: Standard debloating requires no Mi Account. Bootloop-critical packages (SecurityCenter, FindDevice, PackageInstaller) are automatically hard-locked.",
        ),
        UsbGuideBrand::Samsung => (
            &[
                "1. Buka Pengaturan (Settings) → Tentang Ponsel → Informasi Perangkat Lunak (Software Information).",
                "2. Ketuk 'Nomor Versi / Build Number' 7 kali lalu masukkan PIN/pola layar.",
                "3. Kembali ke halaman Pengaturan paling bawah → buka Pilihan Pengembang (Developer Options).",
                "4. Aktifkan 'Debugging USB' (USB Debugging) lalu tekan OK.",
                "5. Colok kabel USB ke PC/Mac → centang 'Selalu izinkan' lalu tekan 'Izinkan / Allow' di layar HP.",
            ],
            &[
                "1. Open Settings → About Phone → Software Information.",
                "2. Tap 'Build Number' 7 times and confirm your lock screen PIN.",
                "3. Return to the bottom of Settings → Developer Options.",
                "4. Toggle 'USB Debugging' ON and confirm.",
                "5. Connect USB → check 'Always allow' and tap 'Allow' on the phone prompt.",
            ],
            "Tips Samsung: Secure Folder & Knox tetap aman 100%. Pengguna Windows yang HP-nya belum terbaca silakan pasang Samsung Android USB Driver resmi.",
            "Samsung tip: Secure Folder & Knox remain 100% intact. Windows users who don't see their phone should install the official Samsung Android USB Driver.",
        ),
        UsbGuideBrand::OppoRealme => (
            &[
                "1. Buka Pengaturan → Tentang Perangkat (About Device) → Versi (Version).",
                "2. Ketuk 'Nomor Kompilasi / Build Number' 7 kali.",
                "3. Kembali ke Pengaturan → Pengaturan Sistem (System Settings) → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB' dan (jika ada) nyalakan 'Nonaktifkan Pemantauan Izin' (Disable Permission Monitoring).",
                "5. Colok kabel USB → pilih mode 'Transfer File / Android Auto' → tekan 'Izinkan' pada dialog RSA.",
            ],
            &[
                "1. Open Settings → About Device → Version.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System Settings → Developer Options.",
                "4. Enable 'USB Debugging' and (if shown) 'Disable Permission Monitoring'.",
                "5. Plug USB → choose 'File Transfer / Android Auto' → approve the RSA prompt.",
            ],
            "Tips OPPO/Realme/OnePlus: Pastikan notifikasi USB diubah ke 'Transfer File', bukan 'Hanya Isi Daya'.",
            "OPPO/Realme/OnePlus tip: Always switch USB mode to 'File Transfer', never 'Charge Only'.",
        ),
        UsbGuideBrand::VivoIqoo => (
            &[
                "1. Buka Pengaturan → Tentang Ponsel → Informasi Perangkat Lunak.",
                "2. Ketuk 'Nomor Versi / Build Number' 7 kali.",
                "3. Kembali ke Pengaturan → Sistem → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB' dan 'Debugging USB (Pengaturan Keamanan)' bila tersedia.",
                "5. Colok kabel USB → ubah ke 'Transfer File' → tekan 'Izinkan' di layar HP.",
            ],
            &[
                "1. Open Settings → About Phone → Software Information.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System → Developer Options.",
                "4. Enable 'USB Debugging' (and 'USB Debugging Security Settings' if present).",
                "5. Connect USB → switch to 'File Transfer' → tap 'Allow'.",
            ],
            "Tips Vivo/iQOO: Jika pop-up izin RSA tidak muncul, matikan lalu nyalakan ulang sakelar Debugging USB saat kabel terpasang.",
            "Vivo/iQOO tip: If the RSA prompt doesn't appear, toggle USB Debugging off and back on while plugged in.",
        ),
        UsbGuideBrand::InfinixTecno => (
            &[
                "1. Buka Pengaturan → Ponsel Saya (My Phone).",
                "2. Ketuk 'Nomor Bentukan / Build Number' 7 kali hingga aktif.",
                "3. Kembali ke Pengaturan → Sistem (System) → Opsi Pengembang.",
                "4. Aktifkan 'Debugging USB'.",
                "5. Gunakan kabel USB data (bukan kabel charger saja) → pilih 'Transfer File' → klik 'Izinkan'.",
            ],
            &[
                "1. Open Settings → My Phone.",
                "2. Tap 'Build Number' 7 times.",
                "3. Go to Settings → System → Developer Options.",
                "4. Turn ON 'USB Debugging'.",
                "5. Use a data USB cable → pick 'File Transfer' → tap 'Allow'.",
            ],
            "Tips Infinix/Tecno/Itel: Setelah terhubung, pilih preset 'Transsion Safe Clean' untuk membasmi game auto-install dari Palm Store / AHA Games!",
            "Transsion tip: Once connected, select 'Transsion Safe Clean' to remove Palm Store / AHA Games auto-installers!",
        ),
        UsbGuideBrand::PixelStock | UsbGuideBrand::CarHeadUnit => (
            &[
                "1. Buka Settings → About Phone.",
                "2. Ketuk 'Build Number' 7 kali lalu konfirmasi PIN layar.",
                "3. Buka Settings → System → Developer Options.",
                "4. Aktifkan 'USB Debugging'.",
                "5. Colok kabel USB data → tekan 'Allow' pada dialog 'Allow USB debugging?'.",
            ],
            &[
                "1. Open Settings → About Phone.",
                "2. Tap 'Build Number' 7 times and confirm your PIN.",
                "3. Go to Settings → System → Developer Options.",
                "4. Enable 'USB Debugging'.",
                "5. Connect USB → tap 'Allow' on the prompt.",
            ],
            "Tips Android 11+: Anda juga bisa menyambungkan perangkat tanpa kabel sama sekali melalui fitur Wi-Fi ADB!",
            "Android 11+ tip: You can also connect completely cable-free using ColkeApp's Wi-Fi ADB feature!",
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
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            for step in steps {
                ui.label(RichText::new(*step).size(12.3).color(c.text));
                ui.add_space(4.0);
            }
            ui.add_space(6.0);
            Frame::new()
                .fill(c.blue_bg)
                .stroke(Stroke::new(1.0, c.border_strong))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(Margin::symmetric(10, 7))
                .show(ui, |ui| {
                    ui.label(RichText::new(tip).size(11.5).color(c.text));
                });
        });
}
