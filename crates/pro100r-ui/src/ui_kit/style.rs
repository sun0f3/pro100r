//! The egui style: the toolkit's own knobs, set once from the theme tokens.
//!
//! The kit paints our own surfaces, but built-in widgets — text fields, scroll
//! areas, separators — come from egui and read `Visuals` and `Style`. Setting
//! them from the same tokens keeps a text field looking like part of the
//! application instead of a foreign control.

use egui::Context;
use pro100r_core::theme::{Theme, Tokens};

use super::{accent, ink, ink_dim, rgb};

/// Installs the application's style on `ctx`. Idempotent: cheap enough to call
/// every frame.
pub fn apply(ctx: &Context) {
    let t = Tokens::get();
    let mut visuals = match Theme::current() {
        Theme::Dark => egui::Visuals::dark(),
        Theme::Light => egui::Visuals::light(),
    };
    visuals.panel_fill = rgb(t.panel);
    visuals.window_fill = rgb(t.surface);
    visuals.extreme_bg_color = rgb(t.field);
    visuals.faint_bg_color = rgb(t.surface);
    visuals.override_text_color = Some(ink());
    visuals.selection.bg_fill = accent();
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, ink());
    visuals.widgets.noninteractive.bg_fill = rgb(t.panel);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, ink_dim());
    visuals.widgets.inactive.bg_fill = rgb(t.field);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, ink());
    visuals.widgets.hovered.bg_fill = rgb(t.raised);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, ink());
    visuals.widgets.active.bg_fill = rgb(t.active);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, ink());
    visuals.widgets.open.bg_fill = rgb(t.field);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, rgb(t.border));
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(t.space_1, t.space_1);
    style.spacing.button_padding = egui::vec2(t.space_2, t.space_1);
    style.spacing.menu_margin = egui::Margin::same(t.space_1 as i8);
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::proportional(t.font_body),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::proportional(t.font_label),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::proportional(t.font_small),
    );
    ctx.set_style(style);
}
