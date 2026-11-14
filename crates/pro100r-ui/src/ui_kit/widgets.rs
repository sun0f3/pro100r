//! Named widgets with the theme's look.
//!
//! Every helper takes a stable `id`, draws with theme tokens and publishes its
//! rectangle into [`super::registry`]. Components never style a button
//! themselves: a new look is a change here, not in every component.

use egui::{
    Align2, Button, CornerRadius, FontId, Response, RichText, Sense, Shape, Stroke, TextEdit, Ui,
    Vec2,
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

/// The eye toggle of the design tree's visibility column.
///
/// An open eye means the panel is visible; the same eye struck through means
/// it is temporarily hidden. Clicking it flips the panel's visibility.
pub fn eye_toggle(ui: &mut Ui, id: &str, hidden: bool) -> Response {
    let t = Tokens::get();
    let extent = t.control_h - t.space_1;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(extent), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let centre = rect.center();
        let rx = rect.width() * 0.28;
        let ry = rect.height() * 0.20;
        let colour = if hidden {
            ink_muted()
        } else if response.hovered() {
            accent()
        } else {
            ink()
        };
        let mut outline = Vec::with_capacity(26);
        for step in 0..=12 {
            let t = step as f32 / 12.0;
            let x = -rx + 2.0 * rx * t;
            let y = -ry * (1.0 - (2.0 * t - 1.0).powi(2));
            outline.push(centre + egui::vec2(x, y));
        }
        for step in 1..=12 {
            let t = step as f32 / 12.0;
            let x = rx - 2.0 * rx * t;
            let y = ry * (1.0 - (2.0 * t - 1.0).powi(2));
            outline.push(centre + egui::vec2(x, y));
        }
        ui.painter()
            .add(Shape::closed_line(outline, Stroke::new(1.2_f32, colour)));
        ui.painter().circle_filled(centre, ry * 0.52, colour);
        if hidden {
            ui.painter().line_segment(
                [
                    centre + egui::vec2(-rx * 1.15, ry * 1.35),
                    centre + egui::vec2(rx * 1.15, -ry * 1.35),
                ],
                Stroke::new(1.6_f32, ink_muted()),
            );
        }
    }
    registry::publish(id, rect);
    response
}

/// The disclosure triangle of a foldable tree row: pointing down when the row
/// is expanded, right when it is collapsed.
pub fn disclosure(ui: &mut Ui, id: &str, expanded: bool) -> Response {
    let t = Tokens::get();
    let extent = t.control_h - t.space_1;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(extent), Sense::click());
    if ui.is_rect_visible(rect) {
        if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.raised));
        }
        let centre = rect.center();
        let radius = extent * 0.22;
        let points = if expanded {
            vec![
                centre + egui::vec2(-radius, -radius * 0.5),
                centre + egui::vec2(radius, -radius * 0.5),
                centre + egui::vec2(0.0, radius * 0.6),
            ]
        } else {
            vec![
                centre + egui::vec2(-radius * 0.5, -radius),
                centre + egui::vec2(-radius * 0.5, radius),
                centre + egui::vec2(radius * 0.6, 0.0),
            ]
        };
        ui.painter()
            .add(egui::Shape::convex_polygon(points, ink(), Stroke::NONE));
    }
    registry::publish(id, rect);
    response
}

/// A full-width row of the design tree. `active` paints the selection,
/// `muted` dims a temporarily hidden panel's name.
pub fn tree_row(ui: &mut Ui, id: &str, label: &str, active: bool, muted: bool) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), t.control_h - t.space_1),
        Sense::click(),
    );
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if active {
            ui.painter().rect_filled(rect, radius, rgb(t.active));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if muted {
            ink_muted()
        } else if active {
            rgb(t.highlight)
        } else {
            ink()
        };
        ui.painter().text(
            rect.left_center() + Vec2::new(t.space_1, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(t.font_label),
            colour,
        );
    }
    registry::publish(id, rect);
    response
}
