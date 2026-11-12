//! Named widgets with the theme's look.
//!
//! Every helper takes a stable `id`, draws with theme tokens and publishes its
//! rectangle into [`super::registry`]. Components never style a button
//! themselves: a new look is a change here, not in every component.

use egui::{
    Align2, Button, CornerRadius, FontId, Response, RichText, Sense, Stroke, TextEdit, Ui, Vec2,
};
use pro100r_core::theme::Tokens;

use super::{accent, ink, ink_muted, registry, rgb};

/// A text button. `active` paints the toggled state, `enabled` dims it.
pub fn button(ui: &mut Ui, id: &str, label: &str, enabled: bool, active: bool) -> Response {
    let t = Tokens::get();
    let (fill, colour) = if !enabled {
        (rgb(t.surface), ink_muted())
    } else if active {
        (rgb(t.active), rgb(t.highlight))
    } else {
        (rgb(t.raised), ink())
    };
    let widget = Button::new(RichText::new(label).color(colour).size(t.font_label))
        .fill(fill)
        .corner_radius(CornerRadius::same(t.radius_sm as u8));
    let response = ui.add_enabled(enabled, widget);
    registry::publish(id, response.rect);
    response
}

/// A checked toggle: a button whose `active` state is the setting's value.
pub fn toggle(ui: &mut Ui, id: &str, label: &str, on: bool, enabled: bool) -> Response {
    button(ui, id, label, enabled, on)
}

/// A one-line text field bound to `buffer`.
pub fn text_field(
    ui: &mut Ui,
    id: &str,
    buffer: &mut String,
    enabled: bool,
    width: f32,
) -> Response {
    let t = Tokens::get();
    let widget = TextEdit::singleline(buffer)
        .id_salt(id)
        .desired_width(width)
        .font(FontId::proportional(t.font_body))
        .margin(Vec2::new(t.space_1, t.space_1));
    let response = ui.add_enabled(enabled, widget);
    registry::publish(id, response.rect);
    response
}

/// One row of a drop-down menu: a label on the left, the shortcut hint on the
/// right, dimmed when the command cannot run.
pub fn menu_row(
    ui: &mut Ui,
    id: &str,
    label: &str,
    shortcut: &str,
    enabled: bool,
    checked: bool,
) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), t.control_h - t.space_1),
        Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.raised));
        }
        let colour = if enabled { ink() } else { ink_muted() };
        let font = FontId::proportional(t.font_body);
        let check = if checked { "✓ " } else { "    " };
        ui.painter().text(
            rect.left_center() + Vec2::new(t.space_1, 0.0),
            Align2::LEFT_CENTER,
            format!("{check}{label}"),
            font.clone(),
            colour,
        );
        let hint = if shortcut.is_empty() {
            String::new()
        } else {
            shortcut.to_string()
        };
        ui.painter().text(
            rect.right_center() - Vec2::new(t.space_2, 0.0),
            Align2::RIGHT_CENTER,
            hint,
            font,
            ink_muted(),
        );
    }
    registry::publish(id, rect);
    response
}

/// A horizontal separator row of a drop-down menu.
pub fn menu_separator(ui: &mut Ui) {
    let t = Tokens::get();
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), t.space_1), Sense::hover());
    ui.painter().hline(
        rect.x_range().shrink(t.space_2),
        rect.center().y,
        Stroke::new(1.0_f32, rgb(Tokens::get().border)),
    );
}

/// A colour swatch button. The selected swatch carries an outline.
pub fn swatch(ui: &mut Ui, id: &str, colour: egui::Color32, selected: bool) -> Response {
    let t = Tokens::get();
    let size = Vec2::splat(t.space_6);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), colour);
        let outline = if selected { accent() } else { rgb(t.border) };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(t.radius_sm as u8),
            Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, outline),
            egui::StrokeKind::Inside,
        );
    }
    registry::publish(id, rect);
    response
}

/// A section heading inside a dialog.
pub fn heading(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.label(RichText::new(label).color(ink()).size(t.font_title));
}

/// Body text.
pub fn body(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.label(RichText::new(label).color(ink()).size(t.font_body));
}

/// Muted hint text.
pub fn muted(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.label(RichText::new(label).color(ink_muted()).size(t.font_small));
}

/// The caption under a ribbon group.
pub fn group_label(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.label(RichText::new(label).color(ink_muted()).size(t.font_micro));
}

/// A vertical rule between ribbon groups.
pub fn rule(ui: &mut Ui, height: f32) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(t.space_2, height), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0_f32, rgb(t.border)),
    );
}
