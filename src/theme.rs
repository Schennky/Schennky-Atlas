//! Dark "neon glass" look inspired by uiverse.io: rounded cards, gradient pills, glow on hover.

use eframe::egui::{
    self, epaint::RectShape, pos2, vec2, Color32, CornerRadius, FontData, FontDefinitions,
    FontFamily, FontId, Frame, Margin, Rect, Response, RichText, Sense, Shadow, Stroke,
    StrokeKind, TextStyle, TextureHandle, TextureId, Ui, Widget,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(10, 10, 17);
pub const PANEL: Color32 = Color32::from_rgb(15, 15, 25);
pub const CARD: Color32 = Color32::from_rgb(23, 23, 37);
pub const INSET: Color32 = Color32::from_rgb(13, 13, 22);
pub const BORDER: Color32 = Color32::from_rgb(42, 42, 64);
pub const TEXT: Color32 = Color32::from_rgb(232, 232, 245);
pub const MUTED: Color32 = Color32::from_rgb(150, 150, 175);
pub const VIOLET: Color32 = Color32::from_rgb(139, 92, 246);
pub const CYAN: Color32 = Color32::from_rgb(34, 211, 238);
pub const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
pub const ORANGE: Color32 = Color32::from_rgb(251, 176, 59);
pub const RED: Color32 = Color32::from_rgb(248, 92, 112);
pub const BLUE: Color32 = Color32::from_rgb(96, 165, 250);
pub const PINK: Color32 = Color32::from_rgb(232, 121, 249);

const FULL: CornerRadius = CornerRadius::same(255);
const UV: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = std::path::PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into()))
        .join("Fonts");
    let mut load = |key: &str, file: &str| {
        let bytes = std::fs::read(dir.join(file)).ok()?;
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
        Some(key.to_string())
    };
    let regular = load("segoe", "segoeui.ttf");
    let semibold = load("segoe-sb", "seguisb.ttf").or_else(|| load("segoe-b", "segoeuib.ttf"));
    let mono = load("cascadia", "CascadiaMono.ttf");
    // Monochrome outlines of Segoe UI Emoji / Symbol cover icons missing from egui's built-in emoji font.
    let fallbacks: Vec<String> =
        [load("segoe-emoji", "seguiemj.ttf"), load("segoe-symbol", "seguisym.ttf")].into_iter().flatten().collect();

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.get_mut(&family).unwrap().extend(fallbacks.iter().cloned());
    }
    let defaults = fonts.families[&FontFamily::Proportional].clone();
    let mut bold_family = defaults.clone();
    if let Some(key) = semibold {
        bold_family.insert(0, key);
    }
    if let Some(key) = regular {
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, key);
    }
    if let Some(key) = mono {
        fonts.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, key);
    }
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);
    ctx.set_fonts(fonts);
}

/// Installs fonts and style, and returns the gradient texture used by accent widgets.
pub fn install(ctx: &egui::Context) -> TextureHandle {
    load_fonts(ctx);
    ctx.style_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, bold(22.0)),
            (TextStyle::Body, FontId::proportional(14.5)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = vec2(10.0, 8.0);
        s.button_padding = vec2(14.0, 7.0);
        s.interact_size.y = 30.0;
        s.window_margin = Margin::same(20);

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.window_corner_radius = CornerRadius::same(20);
        v.window_shadow = Shadow { offset: [0, 18], blur: 50, spread: 0, color: Color32::from_black_alpha(160) };
        v.popup_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(140) };
        v.extreme_bg_color = INSET;
        v.faint_bg_color = PANEL;
        v.hyperlink_color = CYAN;
        v.selection.bg_fill = VIOLET.gamma_multiply(0.6);
        v.selection.stroke = Stroke::new(1.0_f32, VIOLET);
        v.warn_fg_color = ORANGE;
        v.error_fg_color = RED;
        let radius = CornerRadius::same(12);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = radius;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.inactive.weak_bg_fill = CARD;
        v.widgets.inactive.bg_fill = CARD;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(32, 30, 52);
        v.widgets.hovered.bg_fill = Color32::from_rgb(32, 30, 52);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, VIOLET);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        v.widgets.hovered.expansion = 1.0;
        v.widgets.active.weak_bg_fill = Color32::from_rgb(45, 38, 78);
        v.widgets.active.bg_fill = Color32::from_rgb(45, 38, 78);
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, CYAN);
    });

    let width = 256;
    let mut rgba = Vec::with_capacity(width * 4);
    for i in 0..width {
        let t = i as f32 / (width - 1) as f32;
        let c = lerp_color(VIOLET, CYAN, t);
        rgba.extend_from_slice(&[c.r(), c.g(), c.b(), 255]);
    }
    ctx.load_texture(
        "accent-gradient",
        egui::ColorImage::from_rgba_unmultiplied([width, 1], &rgba),
        egui::TextureOptions::LINEAR,
    )
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

fn gradient(ui: &Ui, rect: Rect, radius: CornerRadius, tex: TextureId) {
    ui.painter()
        .add(RectShape::filled(rect, radius, Color32::WHITE).with_texture(tex, UV));
}

fn glow(ui: &Ui, rect: Rect, radius: CornerRadius, color: Color32, strength: f32) {
    if strength > 0.0 {
        ui.painter().add(
            RectShape::filled(rect.expand(3.0), radius, color.gamma_multiply(0.55 * strength))
                .with_blur_width(22.0),
        );
    }
}

/// Gradient pill button with a neon glow on hover (uiverse "glow button").
pub fn primary_button(ui: &mut Ui, tex: TextureId, text: &str, enabled: bool) -> Response {
    let enabled = enabled && ui.is_enabled();
    let galley = ui.painter().layout_no_wrap(text.into(), bold(14.5), Color32::WHITE);
    let size = galley.size() + vec2(40.0, 20.0);
    let (rect, response) =
        ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_responsive(response.id, enabled && response.hovered());
        let rect = rect.translate(vec2(0.0, if response.is_pointer_button_down_on() { 1.0 } else { -hover }));
        let text_color = if enabled {
            glow(ui, rect, FULL, VIOLET, hover);
            gradient(ui, rect, FULL, tex);
            Color32::WHITE
        } else {
            ui.painter().rect(rect, FULL, CARD, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            MUTED
        };
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, text_color);
    }
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Outlined pill button.
pub fn ghost_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(TEXT)).corner_radius(FULL).min_size(vec2(0.0, 32.0))
}

/// iOS-like switch with a gradient track when on.
pub fn toggle<'a>(on: &'a mut bool, tex: TextureId) -> impl Widget + 'a {
    move |ui: &mut Ui| {
        let size = vec2(44.0, 24.0);
        let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        if ui.is_rect_visible(rect) {
            let t = ui.ctx().animate_bool_responsive(response.id, *on);
            if t > 0.0 {
                glow(ui, rect, FULL, VIOLET, t * 0.6);
                ui.painter().add(
                    RectShape::filled(rect, FULL, Color32::WHITE.gamma_multiply(t)).with_texture(tex, UV),
                );
            }
            if t < 1.0 {
                ui.painter().rect(
                    rect,
                    FULL,
                    INSET.gamma_multiply(1.0 - t),
                    Stroke::new(1.0_f32, BORDER.gamma_multiply(1.0 - t)),
                    StrokeKind::Inside,
                );
            }
            let r = rect.height() / 2.0 - 3.0;
            let x = egui::lerp((rect.left() + r + 3.0)..=(rect.right() - r - 3.0), t);
            let knob = if response.hovered() { Color32::WHITE } else { Color32::from_gray(230) };
            ui.painter().circle_filled(pos2(x, rect.center().y), r, knob);
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Small rounded badge with a translucent tint of `color`.
pub fn pill(ui: &mut Ui, text: impl Into<String>, color: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), bold(12.0), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(20.0, 8.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(
            rect,
            FULL,
            color.gamma_multiply(0.14),
            Stroke::new(1.0_f32, color.gamma_multiply(0.45)),
            StrokeKind::Inside,
        );
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    response
}

/// Rounded glass card; the border lights up with `accent` while hovered.
pub fn card<R>(ui: &mut Ui, accent: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut prepared = Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(16)
        .inner_margin(Margin { left: 20, right: 16, top: 14, bottom: 14 })
        .shadow(Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) })
        .begin(ui);
    let inner = add(&mut prepared.content_ui);
    let outer = prepared.frame.widget_rect(prepared.content_ui.min_rect());
    let hover = ui.ctx().animate_bool_responsive(prepared.content_ui.id().with("hover"), ui.rect_contains_pointer(outer));
    if hover > 0.0 {
        prepared.frame.stroke = Stroke::new(1.0_f32, lerp_color(BORDER, accent, hover));
        prepared.frame.shadow.color = Color32::from_black_alpha(110);
        prepared.frame.fill = lerp_color(CARD, Color32::from_rgb(28, 27, 45), hover);
    }
    let response = prepared.end(ui);
    let r = response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(r.left() + 1.0, r.top() + 16.0), pos2(r.left() + 4.0, r.bottom() - 16.0)),
        CornerRadius::same(2),
        accent,
    );
    inner
}

/// Darker inset box for raw technical values.
pub fn inset(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(INSET)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).monospace().color(MUTED));
        });
}

/// Dashboard counter card.
pub fn stat(ui: &mut Ui, value: impl std::fmt::Display, label: &str, color: Color32) {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.35)))
        .corner_radius(16)
        .inner_margin(Margin::symmetric(16, 12))
        .shadow(Shadow { offset: [0, 0], blur: 22, spread: 0, color: color.gamma_multiply(0.12) })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(value.to_string()).font(bold(28.0)).color(color));
            ui.label(RichText::new(label).color(MUTED));
        });
}

/// Sidebar navigation entry: icon, label and an optional counter badge.
pub fn nav_item(ui: &mut Ui, tex: TextureId, icon: &str, text: &str, badge: Option<(usize, Color32)>, selected: bool) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 38.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(12);
        let hover = ui.ctx().animate_bool_responsive(response.id, response.hovered());
        if selected {
            ui.painter().rect_filled(rect, radius, VIOLET.gamma_multiply(0.16));
            ui.painter().add(
                RectShape::filled(
                    Rect::from_min_max(pos2(rect.left(), rect.top() + 8.0), pos2(rect.left() + 3.0, rect.bottom() - 8.0)),
                    CornerRadius::same(2),
                    Color32::WHITE,
                )
                .with_texture(tex, UV),
            );
        } else if hover > 0.0 {
            ui.painter().rect_filled(rect, radius, BORDER.gamma_multiply(0.6 * hover));
        }
        let color = if selected { Color32::WHITE } else { lerp_color(MUTED, TEXT, hover) };
        let icon = ui.painter().layout_no_wrap(icon.into(), FontId::proportional(16.0), color);
        ui.painter().galley(pos2(rect.left() + 14.0, rect.center().y - icon.size().y / 2.0), icon, color);
        let label = ui.painter().layout_no_wrap(text.into(), bold(13.5), color);
        ui.painter().galley(pos2(rect.left() + 42.0, rect.center().y - label.size().y / 2.0), label, color);
        if let Some((count, tint)) = badge.filter(|(n, _)| *n > 0) {
            let galley = ui.painter().layout_no_wrap(count.to_string(), bold(11.5), tint);
            let size = vec2((galley.size().x + 14.0).max(24.0), 20.0);
            let badge = Rect::from_center_size(pos2(rect.right() - 10.0 - size.x / 2.0, rect.center().y), size);
            ui.painter().rect(badge, FULL, tint.gamma_multiply(0.16), Stroke::new(1.0_f32, tint.gamma_multiply(0.5)), StrokeKind::Inside);
            ui.painter().galley(badge.center() - galley.size() / 2.0, galley, tint);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn score_color(score: u32) -> Color32 {
    if score >= 80 {
        GREEN
    } else if score >= 50 {
        ORANGE
    } else {
        RED
    }
}

/// Circular gauge showing a 0-100 score (uiverse "progress ring").
pub fn score_ring(ui: &mut Ui, score: Option<u32>, diameter: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::hover());
    if ui.is_rect_visible(rect) {
        let center = rect.center();
        let width = (diameter * 0.09).max(4.0);
        let radius = diameter / 2.0 - width;
        ui.painter().circle_stroke(center, radius, Stroke::new(width, BORDER));
        let (text, color) = match score {
            Some(s) => (s.to_string(), score_color(s)),
            None => ("—".into(), MUTED),
        };
        if let Some(s) = score {
            let t = ui.ctx().animate_value_with_time(response.id, s as f32 / 100.0, 0.6);
            let steps = 64;
            let points: Vec<_> = (0..=((steps as f32 * t).ceil() as usize))
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * t * i as f32 / (steps as f32 * t).ceil().max(1.0);
                    center + radius * vec2(a.cos(), a.sin())
                })
                .collect();
            ui.painter().add(egui::Shape::circle_filled(center, radius, color.gamma_multiply(0.06)));
            ui.painter().add(egui::Shape::line(points, Stroke::new(width, color)));
        }
        let galley = ui.painter().layout_no_wrap(text, bold(diameter * 0.3), color);
        ui.painter().galley(center - galley.size() / 2.0, galley, color);
    }
    response
}

/// Toast-like notification line.
pub fn toast(ui: &mut Ui, ok: bool, text: &str) {
    let color = if ok { GREEN } else { RED };
    Frame::new()
        .fill(color.gamma_multiply(0.08))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.35)))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(if ok { "✔" } else { "✘" }).color(color).strong());
                ui.label(RichText::new(text).color(TEXT));
            });
        });
}
