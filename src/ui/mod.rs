pub mod about_view;
pub mod device_view;
pub mod history_view;
pub mod packages_view;
pub mod presets_view;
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
            Self {
                dark: true,
                bg_canvas: Color32::from_rgb(13, 17, 23),
                bg_chrome: Color32::from_rgb(18, 23, 32),
                bg_card: Color32::from_rgb(23, 29, 40),
                bg_card_alt: Color32::from_rgb(18, 23, 33),
                bg_wizard: Color32::from_rgb(19, 25, 36),
                bg_hover: Color32::from_rgb(31, 40, 56),
                border: Color32::from_rgb(38, 48, 66),
                border_strong: Color32::from_rgb(56, 70, 96),
                accent: Color32::from_rgb(56, 189, 248),
                accent_btn: Color32::from_rgb(14, 116, 185),
                danger_btn: Color32::from_rgb(190, 38, 48),
                green: Color32::from_rgb(52, 211, 153),
                green_bg: Color32::from_rgb(14, 46, 37),
                green_border: Color32::from_rgb(28, 92, 72),
                blue: Color32::from_rgb(96, 165, 250),
                blue_bg: Color32::from_rgb(18, 38, 68),
                amber: Color32::from_rgb(251, 191, 36),
                amber_bg: Color32::from_rgb(54, 39, 13),
                amber_border: Color32::from_rgb(108, 78, 26),
                red: Color32::from_rgb(248, 113, 113),
                red_bg: Color32::from_rgb(56, 21, 26),
                red_border: Color32::from_rgb(112, 42, 52),
                text: Color32::from_rgb(238, 243, 250),
                text_secondary: Color32::from_rgb(176, 190, 210),
                muted: Color32::from_rgb(126, 142, 166),
                btn_on_solid: Color32::from_rgb(248, 250, 252),
            }
        } else {
            Self {
                dark: false,
                bg_canvas: Color32::from_rgb(244, 246, 250),
                bg_chrome: Color32::from_rgb(255, 255, 255),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_alt: Color32::from_rgb(247, 249, 252),
                bg_wizard: Color32::from_rgb(250, 252, 255),
                bg_hover: Color32::from_rgb(235, 241, 250),
                border: Color32::from_rgb(218, 225, 236),
                border_strong: Color32::from_rgb(186, 198, 218),
                accent: Color32::from_rgb(2, 132, 199),
                accent_btn: Color32::from_rgb(2, 132, 199),
                danger_btn: Color32::from_rgb(210, 42, 52),
                green: Color32::from_rgb(5, 150, 105),
                green_bg: Color32::from_rgb(230, 249, 241),
                green_border: Color32::from_rgb(110, 214, 175),
                blue: Color32::from_rgb(37, 99, 235),
                blue_bg: Color32::from_rgb(232, 242, 255),
                amber: Color32::from_rgb(180, 105, 8),
                amber_bg: Color32::from_rgb(254, 245, 222),
                amber_border: Color32::from_rgb(238, 192, 95),
                red: Color32::from_rgb(205, 38, 48),
                red_bg: Color32::from_rgb(254, 236, 238),
                red_border: Color32::from_rgb(242, 160, 166),
                text: Color32::from_rgb(18, 24, 38),
                text_secondary: Color32::from_rgb(66, 78, 98),
                muted: Color32::from_rgb(110, 124, 148),
                btn_on_solid: Color32::from_rgb(255, 255, 255),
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
        Color32::from_rgb(11, 14, 20)
    } else {
        Color32::from_rgb(238, 242, 248)
    };
    visuals.faint_bg_color = if dark {
        Color32::from_rgb(20, 25, 35)
    } else {
        Color32::from_rgb(245, 248, 252)
    };
    visuals.override_text_color = Some(c.text);

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.window_stroke = Stroke::new(1.0, c.border_strong);

    visuals.selection.bg_fill = c.blue_bg;
    visuals.selection.stroke = Stroke::new(1.0, c.accent);

    let inactive_bg = if dark {
        Color32::from_rgb(28, 36, 50)
    } else {
        Color32::from_rgb(242, 245, 250)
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

pub fn check_colors(c: &ThemeColors, level: CheckLevel) -> (&'static str, Color32, Color32) {
    match level {
        CheckLevel::Pass => ("PASS", c.green, c.green_bg),
        CheckLevel::Warn => ("WARN", c.amber, c.amber_bg),
        CheckLevel::Fail => ("FAIL", c.red, c.red_bg),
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
    p.rect_filled(rect, CornerRadius::same(6), c.blue_bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.2, c.accent),
        egui::StrokeKind::Inside,
    );
    let phone = rect.shrink2(Vec2::new(size * 0.27, size * 0.16));
    p.rect_stroke(
        phone,
        CornerRadius::same(3),
        Stroke::new(1.4, c.accent),
        egui::StrokeKind::Inside,
    );
    let center = phone.center();
    let s = size * 0.16;
    let p1 = Pos2::new(center.x - s * 0.8, center.y + s * 0.05);
    let p2 = Pos2::new(center.x - s * 0.1, center.y + s * 0.75);
    let p3 = Pos2::new(center.x + s * 0.95, center.y - s * 0.65);
    p.line_segment([p1, p2], Stroke::new(1.8, c.green));
    p.line_segment([p2, p3], Stroke::new(1.8, c.green));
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
