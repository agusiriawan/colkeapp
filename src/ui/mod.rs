pub mod about_view;
pub mod device_view;
pub mod experimental_view;
pub mod help_view;
pub mod history_view;
pub mod kpi_view;
pub mod packages_view;
pub mod perf_views;
pub mod phone_stage;
pub mod presets_view;
pub mod stb_view;
pub mod supported_devices_view;
pub mod tools_view;
pub mod wizard_bar;

use crate::i18n::Language;
use crate::models::{CheckLevel, CompatibilityStatus, SafetyTier};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, RichText, Stroke, TextStyle,
    Ui, Vec2,
};

/// Dynamic theme palette supporting both refined macOS Dark Slate and clean Light Mode.
#[derive(Debug, Clone, Copy)]
pub struct ThemeColors {
    pub dark: bool,
    pub bg_canvas: Color32,
    pub bg_chrome: Color32,
    pub bg_card: Color32,
    pub bg_card_alt: Color32,
    pub bg_wizard: Color32,
    pub bg_hover: Color32,

    pub border: Color32,
    pub border_strong: Color32,

    pub accent: Color32,
    pub accent_btn: Color32,
    pub danger_btn: Color32,

    pub green: Color32,
    pub green_bg: Color32,
    pub green_border: Color32,

    pub blue: Color32,
    pub blue_bg: Color32,

    pub amber: Color32,
    pub amber_bg: Color32,
    pub amber_border: Color32,

    pub red: Color32,
    pub red_bg: Color32,
    pub red_border: Color32,

    pub text: Color32,
    pub text_secondary: Color32,
    pub muted: Color32,
    pub btn_on_solid: Color32,
}

impl ThemeColors {
    pub fn from_dark(dark: bool) -> Self {
        if dark {
            // Deep Forest Slate Dark — calm studio green-charcoal counterpart to Sage Light
            Self {
                dark: true,
                bg_canvas: Color32::from_rgb(15, 24, 21),
                bg_chrome: Color32::from_rgb(20, 32, 28),
                bg_card: Color32::from_rgb(25, 39, 34),
                bg_card_alt: Color32::from_rgb(20, 31, 27),
                bg_wizard: Color32::from_rgb(22, 35, 30),
                bg_hover: Color32::from_rgb(33, 51, 45),
                border: Color32::from_rgb(41, 63, 56),
                border_strong: Color32::from_rgb(60, 90, 80),
                accent: Color32::from_rgb(76, 206, 152),
                accent_btn: Color32::from_rgb(29, 107, 78),
                danger_btn: Color32::from_rgb(198, 67, 58),
                green: Color32::from_rgb(64, 214, 150),
                green_bg: Color32::from_rgb(17, 50, 39),
                green_border: Color32::from_rgb(34, 102, 78),
                blue: Color32::from_rgb(98, 178, 224),
                blue_bg: Color32::from_rgb(20, 46, 54),
                amber: Color32::from_rgb(244, 172, 62),
                amber_bg: Color32::from_rgb(56, 42, 17),
                amber_border: Color32::from_rgb(112, 82, 32),
                red: Color32::from_rgb(244, 118, 112),
                red_bg: Color32::from_rgb(58, 25, 26),
                red_border: Color32::from_rgb(116, 48, 50),
                text: Color32::from_rgb(235, 244, 239),
                text_secondary: Color32::from_rgb(178, 198, 189),
                muted: Color32::from_rgb(124, 149, 139),
                btn_on_solid: Color32::from_rgb(245, 251, 248),
            }
        } else {
            // Sage & Deep Forest Studio Light (matching the LogicFlash precision reference)
            Self {
                dark: false,
                bg_canvas: Color32::from_rgb(234, 241, 236),
                bg_chrome: Color32::from_rgb(221, 231, 224),
                bg_card: Color32::from_rgb(244, 248, 245),
                bg_card_alt: Color32::from_rgb(228, 237, 231),
                bg_wizard: Color32::from_rgb(238, 244, 240),
                bg_hover: Color32::from_rgb(214, 228, 219),
                border: Color32::from_rgb(194, 210, 199),
                border_strong: Color32::from_rgb(154, 178, 163),
                accent: Color32::from_rgb(30, 67, 53),
                accent_btn: Color32::from_rgb(30, 67, 53),
                danger_btn: Color32::from_rgb(196, 66, 58),
                green: Color32::from_rgb(25, 135, 84),
                green_bg: Color32::from_rgb(218, 242, 229),
                green_border: Color32::from_rgb(124, 196, 158),
                blue: Color32::from_rgb(34, 102, 138),
                blue_bg: Color32::from_rgb(218, 234, 236),
                amber: Color32::from_rgb(206, 124, 24),
                amber_bg: Color32::from_rgb(250, 239, 216),
                amber_border: Color32::from_rgb(228, 184, 104),
                red: Color32::from_rgb(196, 58, 52),
                red_bg: Color32::from_rgb(249, 228, 226),
                red_border: Color32::from_rgb(228, 156, 152),
                text: Color32::from_rgb(22, 41, 34),
                text_secondary: Color32::from_rgb(56, 82, 72),
                muted: Color32::from_rgb(102, 126, 116),
                btn_on_solid: Color32::from_rgb(245, 251, 247),
            }
        }
    }
}

pub fn apply_pro_theme(ctx: &egui::Context, dark: bool) {
    let c = ThemeColors::from_dark(dark);
    let mut style = (*ctx.global_style()).clone();

    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(20.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(12.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(11.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(11.5, FontFamily::Monospace),
        ),
    ]
    .into();

    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.interact_size = Vec2::new(36.0, 28.0);
    style.spacing.combo_height = 240.0;

    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_fill = c.bg_card;
    visuals.panel_fill = c.bg_canvas;
    visuals.extreme_bg_color = if dark {
        Color32::from_rgb(12, 20, 17)
    } else {
        Color32::from_rgb(249, 252, 250)
    };
    visuals.faint_bg_color = if dark {
        Color32::from_rgb(21, 33, 29)
    } else {
        Color32::from_rgb(238, 244, 240)
    };
    visuals.override_text_color = Some(c.text);

    visuals.window_corner_radius = CornerRadius::same(11);
    visuals.window_stroke = Stroke::new(1.0, c.border_strong);

    visuals.selection.bg_fill = c.green_bg;
    visuals.selection.stroke = Stroke::new(1.0, c.accent);

    let inactive_bg = if dark {
        Color32::from_rgb(29, 45, 39)
    } else {
        Color32::from_rgb(232, 240, 235)
    };

    visuals.widgets.noninteractive.bg_fill = c.bg_card_alt;
    visuals.widgets.noninteractive.weak_bg_fill = c.bg_card_alt;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, c.text_secondary);

    visuals.widgets.inactive.bg_fill = inactive_bg;
    visuals.widgets.inactive.weak_bg_fill = inactive_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, c.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, c.text);

    visuals.widgets.hovered.bg_fill = c.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = c.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, c.accent.linear_multiply(0.75));
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, c.text);

    visuals.widgets.active.bg_fill = c.blue_bg;
    visuals.widgets.active.weak_bg_fill = c.blue_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2, c.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, c.text);

    style.visuals = visuals;
    ctx.set_global_style(style);
}

pub fn card_frame(c: &ThemeColors) -> Frame {
    Frame::new()
        .fill(c.bg_card)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
}

pub fn subtle_card_frame(c: &ThemeColors) -> Frame {
    Frame::new()
        .fill(c.bg_card_alt)
        .stroke(Stroke::new(1.0, c.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
}

pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, fg.linear_multiply(0.45)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

pub fn safety_badge(ui: &mut Ui, c: &ThemeColors, tier: SafetyTier, lang: Language) {
    let (fg, bg) = match tier {
        SafetyTier::Safe => (c.green, c.green_bg),
        SafetyTier::Recommended => (c.blue, c.blue_bg),
        SafetyTier::Caution => (c.amber, c.amber_bg),
        SafetyTier::Critical => (c.red, c.red_bg),
        SafetyTier::Unknown => (c.muted, c.bg_card_alt),
    };
    badge(ui, tier.label(lang), fg, bg);
}

pub fn compat_colors(c: &ThemeColors, status: CompatibilityStatus) -> (Color32, Color32, Color32) {
    match status {
        CompatibilityStatus::Supported => (c.green, c.green_bg, c.green_border),
        CompatibilityStatus::Partial => (c.amber, c.amber_bg, c.amber_border),
        CompatibilityStatus::Unsupported => (c.red, c.red_bg, c.red_border),
    }
}

pub fn check_colors(
    c: &ThemeColors,
    level: CheckLevel,
    lang: Language,
) -> (&'static str, Color32, Color32) {
    match level {
        CheckLevel::Pass => (crate::i18n::tr(lang, "LULUS", "PASS"), c.green, c.green_bg),
        CheckLevel::Warn => (
            crate::i18n::tr(lang, "PERINGATAN", "WARN"),
            c.amber,
            c.amber_bg,
        ),
        CheckLevel::Fail => (crate::i18n::tr(lang, "GAGAL", "FAIL"), c.red, c.red_bg),
        CheckLevel::Info => ("INFO", c.blue, c.blue_bg),
    }
}

pub fn primary_button(
    ui: &mut Ui,
    c: &ThemeColors,
    text: &str,
    enabled: bool,
    fill: Color32,
) -> egui::Response {
    let fg = if enabled { c.btn_on_solid } else { c.muted };
    let bg = if enabled { fill } else { c.bg_card_alt };
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).strong().color(fg))
            .fill(bg)
            .stroke(Stroke::new(
                1.0,
                if enabled {
                    fill.linear_multiply(1.2)
                } else {
                    c.border
                },
            ))
            .corner_radius(CornerRadius::same(7)),
    )
}

pub fn status_dot(ui: &mut Ui, color: Color32, radius: f32) {
    let size = Vec2::splat(radius * 2.0 + 6.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let center = rect.center();
    let painter = ui.painter();
    painter.circle_filled(center, radius + 2.5, color.linear_multiply(0.22));
    painter.circle_filled(center, radius, color);
}

pub fn brand_emblem(ui: &mut Ui, c: &ThemeColors, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let p = ui.painter();
    let fill = if c.dark {
        Color32::from_rgb(28, 62, 49)
    } else {
        Color32::from_rgb(30, 67, 53)
    };
    p.rect_filled(rect, CornerRadius::same(6), fill);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, c.border_strong),
        egui::StrokeKind::Inside,
    );
    let phone = rect.shrink2(Vec2::new(size * 0.27, size * 0.16));
    p.rect_stroke(
        phone,
        CornerRadius::same(3),
        Stroke::new(1.3, Color32::from_rgb(225, 240, 233)),
        egui::StrokeKind::Inside,
    );
    let center = phone.center();
    let s = size * 0.16;
    let p1 = Pos2::new(center.x - s * 0.8, center.y + s * 0.05);
    let p2 = Pos2::new(center.x - s * 0.1, center.y + s * 0.75);
    let p3 = Pos2::new(center.x + s * 0.95, center.y - s * 0.65);
    let bolt_col = Color32::from_rgb(240, 174, 64);
    p.line_segment([p1, p2], Stroke::new(1.8, bolt_col));
    p.line_segment([p2, p3], Stroke::new(1.8, bolt_col));
}

/// Renders the signature studio section kicker (`| [PILL] Subtitle`) from the reference design.
pub fn section_kicker(
    ui: &mut Ui,
    c: &ThemeColors,
    pill: &str,
    subtitle: &str,
    pill_fill: Color32,
) {
    ui.horizontal(|ui| {
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 20.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), pill_fill);
        Frame::new()
            .fill(pill_fill)
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(pill)
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(244, 250, 247)),
                );
            });
        ui.add_space(2.0);
        ui.label(
            RichText::new(subtitle)
                .size(13.0)
                .strong()
                .color(c.text_secondary),
        );
    });
}

pub fn kpi_card(
    ui: &mut Ui,
    c: &ThemeColors,
    title: &str,
    value: &str,
    subtitle: &str,
    accent: Color32,
) {
    card_frame(c).show(ui, |ui| {
        ui.set_min_height(74.0);
        ui.horizontal(|ui| {
            status_dot(ui, accent, 3.5);
            ui.label(RichText::new(title).size(11.0).strong().color(c.muted));
        });
        ui.add_space(4.0);
        ui.label(RichText::new(value).size(18.5).strong().color(accent));
        ui.add_space(2.0);
        ui.label(RichText::new(subtitle).size(11.5).color(c.text_secondary));
    });
}

pub fn paint_step_circle(
    painter: &egui::Painter,
    c: &ThemeColors,
    center: Pos2,
    radius: f32,
    step_num: usize,
    state: wizard_bar::StepState,
    selected: bool,
) {
    let (fill, stroke_col, fg) = match state {
        wizard_bar::StepState::Done => (c.green_bg, c.green, c.green),
        wizard_bar::StepState::Active => (c.blue_bg, c.accent, c.accent),
        wizard_bar::StepState::Warn => (c.amber_bg, c.amber, c.amber),
        wizard_bar::StepState::Error => (c.red_bg, c.red, c.red),
        wizard_bar::StepState::Pending => (c.bg_card_alt, c.border_strong, c.muted),
    };

    if selected {
        painter.circle_filled(center, radius + 3.5, stroke_col.linear_multiply(0.18));
    }
    painter.circle_filled(center, radius, fill);
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(if selected { 1.8 } else { 1.3 }, stroke_col),
    );

    match state {
        wizard_bar::StepState::Done => {
            let p1 = Pos2::new(center.x - radius * 0.42, center.y + radius * 0.02);
            let p2 = Pos2::new(center.x - radius * 0.08, center.y + radius * 0.36);
            let p3 = Pos2::new(center.x + radius * 0.44, center.y - radius * 0.32);
            painter.line_segment([p1, p2], Stroke::new(1.8, fg));
            painter.line_segment([p2, p3], Stroke::new(1.8, fg));
        }
        wizard_bar::StepState::Error => {
            let d = radius * 0.34;
            painter.line_segment(
                [
                    Pos2::new(center.x - d, center.y - d),
                    Pos2::new(center.x + d, center.y + d),
                ],
                Stroke::new(1.8, fg),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + d, center.y - d),
                    Pos2::new(center.x - d, center.y + d),
                ],
                Stroke::new(1.8, fg),
            );
        }
        wizard_bar::StepState::Warn => {
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - radius * 0.42),
                    Pos2::new(center.x, center.y + radius * 0.12),
                ],
                Stroke::new(1.9, fg),
            );
            painter.circle_filled(Pos2::new(center.x, center.y + radius * 0.38), 1.3, fg);
        }
        wizard_bar::StepState::Active | wizard_bar::StepState::Pending => {
            painter.text(
                center,
                egui::Align2::CENTER_CENTER,
                step_num.to_string(),
                FontId::new(11.5, FontFamily::Proportional),
                fg,
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIconKind {
    Cache,
    Memory,
    Media,
    ShieldCheck,
    Smartphone,
    Bolt,
    Boxes,
    Gamepad,
    HardDrive,
    HistoryClock,
    BackupZip,
    InfoSpark,
    Trophy,
    Flask,
    ChatBubble,
}

/// Allocates and paints a crisp vector squircle icon for Deck Cards, headers, and empty states.
pub fn tool_icon(
    ui: &mut Ui,
    kind: ToolIconKind,
    size: f32,
    fg: Color32,
    bg: Color32,
    active: bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint_tool_icon(ui.painter(), rect, kind, fg, bg, active);
}

/// Paints a bare vector glyph (without squircle frame) — ideal for sidebar nav items.
pub fn paint_mini_icon(p: &egui::Painter, rect: egui::Rect, kind: ToolIconKind, fg: Color32) {
    paint_icon_glyph(p, rect, kind, fg, Color32::TRANSPARENT);
}

pub fn paint_tool_icon(
    p: &egui::Painter,
    rect: egui::Rect,
    kind: ToolIconKind,
    fg: Color32,
    bg: Color32,
    active: bool,
) {
    let size = rect.width().min(rect.height());
    let radius = (size * 0.24).clamp(6.0, 14.0) as u8;

    if active {
        p.rect_filled(
            rect.expand(2.5),
            CornerRadius::same(radius.saturating_add(2)),
            fg.linear_multiply(0.14),
        );
    }
    p.rect_filled(rect, CornerRadius::same(radius), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(
            if active { 1.4 } else { 1.0 },
            fg.linear_multiply(if active { 0.85 } else { 0.42 }),
        ),
        egui::StrokeKind::Inside,
    );

    paint_icon_glyph(p, rect.shrink(size * 0.20), kind, fg, bg);
}

fn paint_icon_glyph(
    p: &egui::Painter,
    rect: egui::Rect,
    kind: ToolIconKind,
    fg: Color32,
    bg: Color32,
) {
    let size = rect.width().min(rect.height());
    let c = rect.center();
    let s = size * 0.46;
    let sw = (size * 0.085).clamp(1.3, 2.3);

    match kind {
        ToolIconKind::Cache => {
            let bar_w = s * 1.65;
            let bar_h = s * 0.34;
            for (idx, dy) in [-0.58_f32, 0.02, 0.62].iter().enumerate() {
                let bx = c.x - bar_w * 0.56;
                let by = c.y + s * *dy - bar_h * 0.5;
                let w_scale = if idx == 0 { 0.78 } else { 1.0 };
                let r =
                    egui::Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bar_w * w_scale, bar_h));
                p.rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(sw, fg),
                    egui::StrokeKind::Inside,
                );
                p.circle_filled(
                    Pos2::new(r.left() + bar_h * 0.65, r.center().y),
                    sw * 0.52,
                    fg,
                );
            }
            let sc = Pos2::new(c.x + s * 0.74, c.y - s * 0.62);
            let sr = s * 0.38;
            p.line_segment(
                [Pos2::new(sc.x - sr, sc.y), Pos2::new(sc.x + sr, sc.y)],
                Stroke::new(sw, fg),
            );
            p.line_segment(
                [Pos2::new(sc.x, sc.y - sr), Pos2::new(sc.x, sc.y + sr)],
                Stroke::new(sw, fg),
            );
            p.circle_filled(sc, sw * 0.72, fg);
        }
        ToolIconKind::Memory => {
            let chip = egui::Rect::from_center_size(c, Vec2::splat(s * 1.38));
            p.rect_stroke(
                chip,
                CornerRadius::same(3),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            let core = egui::Rect::from_center_size(c, Vec2::splat(s * 0.64));
            p.rect_filled(core, CornerRadius::same(2), fg.linear_multiply(0.32));
            p.rect_stroke(
                core,
                CornerRadius::same(2),
                Stroke::new(sw * 0.85, fg),
                egui::StrokeKind::Inside,
            );
            let pin_len = s * 0.28;
            for offset in [-0.40_f32, 0.0, 0.40] {
                let px = c.x + s * offset;
                let py = c.y + s * offset;
                p.line_segment(
                    [
                        Pos2::new(px, chip.top() - pin_len),
                        Pos2::new(px, chip.top()),
                    ],
                    Stroke::new(sw, fg),
                );
                p.line_segment(
                    [
                        Pos2::new(px, chip.bottom()),
                        Pos2::new(px, chip.bottom() + pin_len),
                    ],
                    Stroke::new(sw, fg),
                );
                p.line_segment(
                    [
                        Pos2::new(chip.left() - pin_len, py),
                        Pos2::new(chip.left(), py),
                    ],
                    Stroke::new(sw, fg),
                );
                p.line_segment(
                    [
                        Pos2::new(chip.right(), py),
                        Pos2::new(chip.right() + pin_len, py),
                    ],
                    Stroke::new(sw, fg),
                );
            }
        }
        ToolIconKind::Media => {
            let frame = egui::Rect::from_center_size(
                Pos2::new(c.x - s * 0.14, c.y - s * 0.06),
                Vec2::new(s * 1.60, s * 1.32),
            );
            p.rect_stroke(
                frame,
                CornerRadius::same(3),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            p.circle_filled(
                Pos2::new(
                    frame.left() + frame.width() * 0.30,
                    frame.top() + frame.height() * 0.32,
                ),
                sw * 0.90,
                fg,
            );
            let m1 = Pos2::new(
                frame.left() + frame.width() * 0.12,
                frame.bottom() - frame.height() * 0.16,
            );
            let m2 = Pos2::new(
                frame.left() + frame.width() * 0.42,
                frame.top() + frame.height() * 0.52,
            );
            let m3 = Pos2::new(
                frame.left() + frame.width() * 0.64,
                frame.bottom() - frame.height() * 0.24,
            );
            p.line_segment([m1, m2], Stroke::new(sw, fg));
            p.line_segment([m2, m3], Stroke::new(sw, fg));

            let pc = Pos2::new(c.x + s * 0.66, c.y + s * 0.50);
            let pr = s * 0.46;
            if bg != Color32::TRANSPARENT {
                p.circle_filled(pc, pr, bg);
            }
            p.circle_stroke(pc, pr, Stroke::new(sw, fg));
            let t_sz = pr * 0.46;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(pc.x - t_sz * 0.55, pc.y - t_sz * 0.85),
                    Pos2::new(pc.x + t_sz * 0.95, pc.y),
                    Pos2::new(pc.x - t_sz * 0.55, pc.y + t_sz * 0.85),
                ],
                fg,
                Stroke::NONE,
            ));
        }
        ToolIconKind::ShieldCheck => {
            let pts = vec![
                Pos2::new(c.x, c.y - s * 0.95),
                Pos2::new(c.x + s * 0.82, c.y - s * 0.58),
                Pos2::new(c.x + s * 0.72, c.y + s * 0.34),
                Pos2::new(c.x, c.y + s * 0.98),
                Pos2::new(c.x - s * 0.72, c.y + s * 0.34),
                Pos2::new(c.x - s * 0.82, c.y - s * 0.58),
            ];
            p.add(egui::Shape::convex_polygon(
                pts,
                fg.linear_multiply(0.14),
                Stroke::new(sw, fg),
            ));
            let k1 = Pos2::new(c.x - s * 0.34, c.y + s * 0.02);
            let k2 = Pos2::new(c.x - s * 0.06, c.y + s * 0.32);
            let k3 = Pos2::new(c.x + s * 0.40, c.y - s * 0.28);
            p.line_segment([k1, k2], Stroke::new(sw * 1.15, fg));
            p.line_segment([k2, k3], Stroke::new(sw * 1.15, fg));
        }
        ToolIconKind::Smartphone => {
            let body = egui::Rect::from_center_size(c, Vec2::new(s * 1.24, s * 1.88));
            p.rect_stroke(
                body,
                CornerRadius::same(4),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - s * 0.22, body.top() + s * 0.26),
                    Pos2::new(c.x + s * 0.22, body.top() + s * 0.26),
                ],
                Stroke::new(sw * 0.9, fg),
            );
            p.line_segment(
                [
                    Pos2::new(c.x - s * 0.26, body.bottom() - s * 0.24),
                    Pos2::new(c.x + s * 0.26, body.bottom() - s * 0.24),
                ],
                Stroke::new(sw * 0.95, fg),
            );
        }
        ToolIconKind::Bolt => {
            let pts = [
                Pos2::new(c.x + s * 0.14, c.y - s * 0.95),
                Pos2::new(c.x - s * 0.58, c.y + s * 0.08),
                Pos2::new(c.x + s * 0.04, c.y + s * 0.08),
                Pos2::new(c.x - s * 0.18, c.y + s * 0.95),
                Pos2::new(c.x + s * 0.58, c.y - s * 0.10),
                Pos2::new(c.x - s * 0.02, c.y - s * 0.10),
            ];
            for i in 0..pts.len() {
                p.line_segment([pts[i], pts[(i + 1) % pts.len()]], Stroke::new(sw, fg));
            }
        }
        ToolIconKind::Boxes => {
            let gap = s * 0.18;
            let cell = s * 0.72;
            let positions = [
                (c.x - cell - gap * 0.5, c.y - cell - gap * 0.5, false),
                (c.x + gap * 0.5, c.y - cell - gap * 0.5, true),
                (c.x - cell - gap * 0.5, c.y + gap * 0.5, false),
                (c.x + gap * 0.5, c.y + gap * 0.5, false),
            ];
            for (x, y, filled) in positions {
                let r = egui::Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell));
                if filled {
                    p.rect_filled(r, CornerRadius::same(3), fg.linear_multiply(0.32));
                }
                p.rect_stroke(
                    r,
                    CornerRadius::same(3),
                    Stroke::new(sw, fg),
                    egui::StrokeKind::Inside,
                );
            }
        }
        ToolIconKind::Gamepad => {
            let body = egui::Rect::from_center_size(c, Vec2::new(s * 1.88, s * 1.18));
            p.rect_stroke(
                body,
                CornerRadius::same(6),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            let dx = c.x - s * 0.44;
            let ds = s * 0.24;
            p.line_segment(
                [Pos2::new(dx - ds, c.y), Pos2::new(dx + ds, c.y)],
                Stroke::new(sw, fg),
            );
            p.line_segment(
                [Pos2::new(dx, c.y - ds), Pos2::new(dx, c.y + ds)],
                Stroke::new(sw, fg),
            );
            p.circle_filled(Pos2::new(c.x + s * 0.36, c.y + s * 0.14), sw * 0.85, fg);
            p.circle_filled(Pos2::new(c.x + s * 0.60, c.y - s * 0.14), sw * 0.85, fg);
        }
        ToolIconKind::HardDrive => {
            let body = egui::Rect::from_center_size(c, Vec2::new(s * 1.76, s * 1.38));
            p.rect_stroke(
                body,
                CornerRadius::same(4),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            let split_y = body.bottom() - body.height() * 0.38;
            p.line_segment(
                [
                    Pos2::new(body.left() + 1.0, split_y),
                    Pos2::new(body.right() - 1.0, split_y),
                ],
                Stroke::new(sw * 0.9, fg),
            );
            p.circle_filled(
                Pos2::new(body.right() - s * 0.34, (split_y + body.bottom()) * 0.5),
                sw * 0.78,
                fg,
            );
            p.line_segment(
                [
                    Pos2::new(body.left() + s * 0.26, (split_y + body.bottom()) * 0.5),
                    Pos2::new(body.left() + s * 0.76, (split_y + body.bottom()) * 0.5),
                ],
                Stroke::new(sw * 0.85, fg),
            );
        }
        ToolIconKind::HistoryClock => {
            let r = s * 0.86;
            p.circle_stroke(c, r, Stroke::new(sw, fg));
            p.line_segment(
                [c, Pos2::new(c.x, c.y - r * 0.54)],
                Stroke::new(sw * 1.05, fg),
            );
            p.line_segment(
                [c, Pos2::new(c.x + r * 0.44, c.y + r * 0.18)],
                Stroke::new(sw * 1.05, fg),
            );
            p.circle_filled(c, sw * 0.75, fg);
        }
        ToolIconKind::BackupZip => {
            let box_r = egui::Rect::from_center_size(
                Pos2::new(c.x, c.y + s * 0.14),
                Vec2::new(s * 1.62, s * 1.30),
            );
            p.rect_stroke(
                box_r,
                CornerRadius::same(3),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            let lid = egui::Rect::from_center_size(
                Pos2::new(c.x, box_r.top() - s * 0.14),
                Vec2::new(s * 1.84, s * 0.34),
            );
            p.rect_filled(lid, CornerRadius::same(2), fg.linear_multiply(0.25));
            p.rect_stroke(
                lid,
                CornerRadius::same(2),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            p.line_segment(
                [
                    Pos2::new(c.x - s * 0.24, box_r.center().y),
                    Pos2::new(c.x + s * 0.24, box_r.center().y),
                ],
                Stroke::new(sw * 1.1, fg),
            );
        }
        ToolIconKind::InfoSpark => {
            let r = s * 0.86;
            p.circle_stroke(c, r, Stroke::new(sw, fg));
            p.circle_filled(Pos2::new(c.x, c.y - r * 0.40), sw * 0.78, fg);
            p.line_segment(
                [
                    Pos2::new(c.x, c.y - r * 0.08),
                    Pos2::new(c.x, c.y + r * 0.50),
                ],
                Stroke::new(sw * 1.1, fg),
            );
        }
        ToolIconKind::Trophy => {
            // Crisp geometric victory trophy (cup + twin handles + stem + base)
            let cup = egui::Rect::from_min_max(
                Pos2::new(c.x - s * 0.56, c.y - s * 0.88),
                Pos2::new(c.x + s * 0.56, c.y + s * 0.14),
            );
            p.rect_filled(cup, CornerRadius::same(4), fg.linear_multiply(0.18));
            p.rect_stroke(
                cup,
                CornerRadius::same(4),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            // Left & right handles
            let lh = egui::Rect::from_min_max(
                Pos2::new(c.x - s * 0.92, c.y - s * 0.68),
                Pos2::new(cup.left() + 1.0, c.y - s * 0.08),
            );
            let rh = egui::Rect::from_min_max(
                Pos2::new(cup.right() - 1.0, c.y - s * 0.68),
                Pos2::new(c.x + s * 0.92, c.y - s * 0.08),
            );
            p.rect_stroke(
                lh,
                CornerRadius::same(4),
                Stroke::new(sw * 0.9, fg),
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                rh,
                CornerRadius::same(4),
                Stroke::new(sw * 0.9, fg),
                egui::StrokeKind::Inside,
            );
            // Stem & pedestal
            p.line_segment(
                [Pos2::new(c.x, cup.bottom()), Pos2::new(c.x, c.y + s * 0.62)],
                Stroke::new(sw * 1.1, fg),
            );
            p.line_segment(
                [
                    Pos2::new(c.x - s * 0.52, c.y + s * 0.66),
                    Pos2::new(c.x + s * 0.52, c.y + s * 0.66),
                ],
                Stroke::new(sw * 1.25, fg),
            );
            p.line_segment(
                [
                    Pos2::new(c.x - s * 0.66, c.y + s * 0.90),
                    Pos2::new(c.x + s * 0.66, c.y + s * 0.90),
                ],
                Stroke::new(sw * 1.35, fg),
            );
        }
        ToolIconKind::Flask => {
            // Crisp laboratory Erlenmeyer flask (rim + neck + flared conical base + liquid fill)
            let rim_y = c.y - s * 0.90;
            let neck_w = s * 0.28;
            let neck_bot_y = c.y - s * 0.26;
            let base_y = c.y + s * 0.88;
            let base_w = s * 0.82;

            // Liquid fill in lower cone
            let liq_y = c.y + s * 0.26;
            let liq_w = s * 0.54;
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(c.x - liq_w, liq_y),
                    Pos2::new(c.x + liq_w, liq_y),
                    Pos2::new(c.x + base_w, base_y),
                    Pos2::new(c.x - base_w, base_y),
                ],
                fg.linear_multiply(0.24),
                Stroke::NONE,
            ));

            // Rim bar
            p.line_segment(
                [
                    Pos2::new(c.x - neck_w * 1.35, rim_y),
                    Pos2::new(c.x + neck_w * 1.35, rim_y),
                ],
                Stroke::new(sw * 1.05, fg),
            );
            // Flask outline
            let pts = [
                Pos2::new(c.x - neck_w, rim_y),
                Pos2::new(c.x - neck_w, neck_bot_y),
                Pos2::new(c.x - base_w, base_y),
                Pos2::new(c.x + base_w, base_y),
                Pos2::new(c.x + neck_w, neck_bot_y),
                Pos2::new(c.x + neck_w, rim_y),
            ];
            for i in 0..(pts.len() - 1) {
                p.line_segment([pts[i], pts[i + 1]], Stroke::new(sw, fg));
            }
            // Bubble dots inside liquid
            p.circle_filled(Pos2::new(c.x - s * 0.16, c.y + s * 0.56), sw * 0.58, fg);
            p.circle_filled(Pos2::new(c.x + s * 0.22, c.y + s * 0.44), sw * 0.45, fg);
        }
        ToolIconKind::ChatBubble => {
            let box_rect = egui::Rect::from_center_size(
                Pos2::new(c.x, c.y - s * 0.12),
                Vec2::new(s * 1.66, s * 1.24),
            );
            p.rect_stroke(
                box_rect,
                CornerRadius::same(4),
                Stroke::new(sw, fg),
                egui::StrokeKind::Inside,
            );
            let tail_a = Pos2::new(box_rect.left() + s * 0.34, box_rect.bottom());
            let tail_tip = Pos2::new(box_rect.left() + s * 0.18, box_rect.bottom() + s * 0.36);
            let tail_b = Pos2::new(box_rect.left() + s * 0.68, box_rect.bottom());
            p.line_segment([tail_a, tail_tip], Stroke::new(sw, fg));
            p.line_segment([tail_tip, tail_b], Stroke::new(sw, fg));
            // Two neat message lines inside bubble
            p.line_segment(
                [
                    Pos2::new(box_rect.left() + s * 0.34, box_rect.center().y - s * 0.18),
                    Pos2::new(box_rect.right() - s * 0.34, box_rect.center().y - s * 0.18),
                ],
                Stroke::new(sw * 0.9, fg),
            );
            p.line_segment(
                [
                    Pos2::new(box_rect.left() + s * 0.34, box_rect.center().y + s * 0.18),
                    Pos2::new(box_rect.right() - s * 0.62, box_rect.center().y + s * 0.18),
                ],
                Stroke::new(sw * 0.9, fg),
            );
        }
    }
}

/// Configuration for the unified studio Deck Card across Device Check, Presets, Packages, History, and Tools.
pub struct DeckCardSpec<'a> {
    pub icon: ToolIconKind,
    pub title: &'a str,
    pub subtitle: &'a str,
    pub accent: Color32,
    pub icon_bg: Color32,
    pub pill_text: String,
    pub pill_fg: Color32,
    pub pill_bg: Color32,
    pub metric_left: String,
    pub metric_right: String,
    pub progress: Option<f32>,
    pub selected: bool,
    pub clickable: bool,
}

/// Renders a unified proportional Deck Card with vector squircle icon, live telemetry bar,
/// glowing top strip when selected, and hover feedback when clickable. Returns `true` if clicked.
pub fn deck_card(
    ui: &mut Ui,
    c: &ThemeColors,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    spec: &DeckCardSpec<'_>,
) -> bool {
    let card_bg = if spec.selected {
        if c.dark {
            Color32::from_rgb(28, 45, 39)
        } else {
            Color32::from_rgb(235, 244, 238)
        }
    } else {
        c.bg_card
    };
    let card_stroke = if spec.selected {
        Stroke::new(1.6, spec.accent)
    } else {
        Stroke::new(1.0, c.border)
    };

    let inner = Frame::new()
        .fill(card_bg)
        .stroke(card_stroke)
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(13, 11))
        .show(ui, |ui| {
            ui.set_min_height(90.0);
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                tool_icon(
                    ui,
                    spec.icon,
                    40.0,
                    spec.accent,
                    spec.icon_bg,
                    spec.selected,
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(spec.title).size(13.8).strong().color(
                            if spec.selected {
                                c.text
                            } else {
                                c.text_secondary
                            },
                        ));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            badge(ui, &spec.pill_text, spec.pill_fg, spec.pill_bg);
                        });
                    });
                    ui.add_space(1.0);
                    ui.label(RichText::new(spec.subtitle).size(11.0).color(c.muted));
                });
            });

            ui.add_space(9.0);

            if let Some(frac) = spec.progress {
                ui.add(
                    egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                        .desired_height(4.5)
                        .corner_radius(CornerRadius::same(3))
                        .fill(spec.pill_fg),
                );
            } else {
                let (bar_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 4.5),
                    egui::Sense::hover(),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(3), c.border);
                let fill_w = bar_rect.width() * if spec.selected { 0.48 } else { 0.24 };
                let active_bar =
                    egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
                ui.painter().rect_filled(
                    active_bar,
                    CornerRadius::same(3),
                    spec.accent
                        .linear_multiply(if spec.selected { 0.85 } else { 0.45 }),
                );
            }
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new(&spec.metric_left).size(11.0).strong().color(
                    if spec.selected {
                        c.text
                    } else {
                        c.text_secondary
                    },
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(&spec.metric_right)
                            .size(11.0)
                            .strong()
                            .color(spec.accent),
                    );
                });
            });
        });

    if spec.selected {
        let r = inner.response.rect;
        let bar = egui::Rect::from_min_max(
            Pos2::new(r.left() + 18.0, r.top() + 1.0),
            Pos2::new(r.right() - 18.0, r.top() + 4.0),
        );
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), spec.accent);
    }

    if !spec.clickable {
        return false;
    }

    let resp = ui.interact(
        inner.response.rect,
        ui.scope_id().with(id_salt),
        egui::Sense::click(),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if !spec.selected {
            ui.painter().rect_stroke(
                inner.response.rect,
                CornerRadius::same(11),
                Stroke::new(1.2, spec.accent.linear_multiply(0.65)),
                egui::StrokeKind::Inside,
            );
        }
    }
    resp.clicked()
}
