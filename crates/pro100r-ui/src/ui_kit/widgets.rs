//! Named widgets with the theme's look.
//!
//! Every helper takes a stable `id`, draws with theme tokens and publishes its
//! rectangle into [`super::registry`]. Components never style a button
//! themselves: a new look is a change here, not in every component.

use egui::{
    Align2, Button, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, TextEdit, Ui, Vec2,
};
use pro100r_core::theme::Tokens;

use super::{accent, ink, ink_dim, ink_muted, registry, rgb};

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

/// The width of `label` in `font`, for exact-size bar and tab widgets.
fn text_width(ui: &Ui, label: &str, font: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// A borderless bar button: the menu bar's labels, and other chrome that
/// should read as text until hovered.
pub fn bar_button(ui: &mut Ui, id: &str, label: &str, enabled: bool, active: bool) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_body);
    let width = text_width(ui, label, &font) + t.space_2 * 2.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, t.control_h), sense);
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if active {
            ui.painter().rect_filled(rect, radius, rgb(t.active));
        } else if enabled && response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if !enabled {
            ink_muted()
        } else if active || response.hovered() {
            ink()
        } else {
            ink_muted()
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, colour);
    }
    registry::publish(id, rect);
    response
}

/// A CommandManager tab: flat until active; the active tab is a surface card
/// with a 2 px accent top edge.
pub fn tab(ui: &mut Ui, id: &str, label: &str, active: bool) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_label);
    let width = text_width(ui, label, &font) + t.space_3 * 2.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, t.ribbon_tab_h), Sense::click());
    if ui.is_rect_visible(rect) {
        if active {
            let radius = CornerRadius {
                nw: t.radius_sm as u8,
                ne: t.radius_sm as u8,
                sw: 0,
                se: 0,
            };
            ui.painter().rect_filled(rect, radius, rgb(t.surface));
            let edge = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 2.0));
            ui.painter().rect_filled(edge, CornerRadius::ZERO, accent());
        } else if response.hovered() {
            let radius = CornerRadius {
                nw: t.radius_sm as u8,
                ne: t.radius_sm as u8,
                sw: 0,
                se: 0,
            };
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if active || response.hovered() {
            ink()
        } else {
            ink_muted()
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, colour);
    }
    registry::publish(id, rect);
    response
}

/// A ribbon command: a quiet text tile that only shows its fill on hover and
/// when toggled on.
pub fn tool_button(ui: &mut Ui, id: &str, label: &str, enabled: bool, active: bool) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_label);
    let width = (text_width(ui, label, &font) + t.space_2 * 2.0).max(44.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, t.control_h), sense);
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if active {
            ui.painter().rect_filled(rect, radius, rgb(t.active));
        } else if enabled && response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if !enabled {
            ink_muted()
        } else if active {
            rgb(t.highlight)
        } else if response.hovered() {
            ink()
        } else {
            ink_dim()
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, colour);
    }
    registry::publish(id, rect);
    response
}

/// A segment of a segmented control: the heads-up view switcher, projection
/// groups. The active segment is the one filled control.
pub fn segment(ui: &mut Ui, id: &str, label: &str, active: bool) -> Response {
    let t = Tokens::get();
    let font = FontId::proportional(t.font_small);
    let width = (text_width(ui, label, &font) + t.space_2 * 2.0).max(36.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, t.control_h - 2.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if active {
            ui.painter().rect_filled(rect, radius, rgb(t.accent_deep));
        } else if response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if active {
            rgb(t.on_accent)
        } else if response.hovered() {
            ink()
        } else {
            ink_muted()
        };
        ui.painter()
            .text(rect.center(), Align2::CENTER_CENTER, label, font, colour);
    }
    registry::publish(id, rect);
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
    let font = FontId::proportional(Tokens::get().font_body);
    text_field_impl(ui, id, buffer, enabled, width, "", font)
}

/// A one-line text field with placeholder text.
pub fn text_field_hint(
    ui: &mut Ui,
    id: &str,
    buffer: &mut String,
    enabled: bool,
    width: f32,
    hint: &str,
) -> Response {
    let font = FontId::proportional(Tokens::get().font_body);
    text_field_impl(ui, id, buffer, enabled, width, hint, font)
}

/// A technical text field: dimensions and coordinates in monospace.
pub fn text_field_mono(
    ui: &mut Ui,
    id: &str,
    buffer: &mut String,
    enabled: bool,
    width: f32,
) -> Response {
    let font = FontId::monospace(Tokens::get().font_body);
    text_field_impl(ui, id, buffer, enabled, width, "", font)
}

fn text_field_impl(
    ui: &mut Ui,
    id: &str,
    buffer: &mut String,
    enabled: bool,
    width: f32,
    hint: &str,
    font: FontId,
) -> Response {
    let t = Tokens::get();
    let widget = TextEdit::singleline(buffer)
        .id_salt(id)
        .desired_width(width)
        .hint_text(hint)
        .font(font)
        .margin(Vec2::new(t.space_1, t.space_1));
    let response = ui.add_enabled(enabled, widget);
    if ui.is_rect_visible(response.rect) {
        let stroke = if response.has_focus() {
            accent()
        } else {
            rgb(t.border)
        };
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(t.radius_sm as u8),
            Stroke::new(1.0_f32, stroke),
            egui::StrokeKind::Inside,
        );
    }
    registry::publish(id, response.rect);
    response
}

/// The full-width header strip of a Docker.
pub fn panel_header(ui: &mut Ui, id: &str, title: &str) -> Rect {
    let t = Tokens::get();
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), t.docker_h), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.raised));
        ui.painter().text(
            rect.left_center() + Vec2::new(t.space_2, 0.0),
            Align2::LEFT_CENTER,
            title.to_uppercase(),
            FontId::proportional(t.font_micro),
            ink_muted(),
        );
    }
    registry::publish(id, rect);
    rect
}

/// A 1 px horizontal hairline across the available width.
pub fn hairline(ui: &mut Ui) {
    let t = Tokens::get();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, rgb(t.border)),
    );
}

/// An uppercase micro label above a card or a group of fields.
pub fn section_label(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.label(
        RichText::new(label.to_uppercase())
            .color(ink_muted())
            .size(t.font_micro),
    );
}

/// The primary action of a dialog: the one filled control.
pub fn primary_button(ui: &mut Ui, id: &str, label: &str, enabled: bool) -> Response {
    primary_button_sized(ui, id, label, enabled, 0.0)
}

/// A primary action with a minimum width, for a rail's full-width button.
pub fn primary_button_sized(
    ui: &mut Ui,
    id: &str,
    label: &str,
    enabled: bool,
    width: f32,
) -> Response {
    let t = Tokens::get();
    let widget = Button::new(
        RichText::new(label)
            .color(rgb(t.on_accent))
            .size(t.font_label),
    )
    .fill(rgb(t.accent_deep))
    .corner_radius(CornerRadius::same(t.radius_sm as u8))
    .min_size(Vec2::new(width, t.control_h + 6.0));
    let response = ui.add_enabled(enabled, widget);
    registry::publish(id, response.rect);
    response
}

/// A lock toggle drawn from lines, not an emoji. `locked` paints the shackle
/// closed in the lock colour; unlocked shows an open, muted shackle.
pub fn lock_toggle(ui: &mut Ui, id: &str, locked: bool) -> Response {
    let t = Tokens::get();
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(t.control_h), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let colour = if locked { rgb(t.lock) } else { ink_muted() };
        let centre = rect.center();
        let body = Rect::from_center_size(centre + Vec2::new(0.0, 2.0), Vec2::new(10.0, 8.0));
        ui.painter().rect_stroke(
            body,
            CornerRadius::same(2),
            Stroke::new(1.3_f32, colour),
            egui::StrokeKind::Inside,
        );
        let arch_radius = 3.5;
        let arch = centre + Vec2::new(0.0, -2.0);
        let mut points = Vec::with_capacity(9);
        for step in 0..=8 {
            let angle = std::f32::consts::PI * (step as f32 / 8.0);
            points.push(arch + Vec2::new(-arch_radius * angle.cos(), -arch_radius * angle.sin()));
        }
        ui.painter()
            .add(Shape::line(points, Stroke::new(1.3_f32, colour)));
        ui.painter()
            .circle_filled(centre + Vec2::new(0.0, 2.0), 1.2, colour);
    }
    registry::publish(id, rect);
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
    ui.label(
        RichText::new(label.to_uppercase())
            .color(ink_muted())
            .size(t.font_micro),
    );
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

/// The kind glyph at the start of a design-tree row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeGlyph {
    Panel,
    Group,
}

/// A full-width row of the design tree. `active` paints the selection,
/// `muted` dims a temporarily hidden panel's name.
pub fn tree_row(
    ui: &mut Ui,
    id: &str,
    label: &str,
    active: bool,
    muted: bool,
    glyph: TreeGlyph,
) -> Response {
    let t = Tokens::get();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), t.control_h), Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::same(t.radius_sm as u8);
        if active {
            ui.painter().rect_filled(rect, radius, rgb(t.accent_soft));
            let edge =
                Color32::from_rgba_unmultiplied(accent().r(), accent().g(), accent().b(), 90);
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0_f32, edge),
                egui::StrokeKind::Inside,
            );
        } else if response.hovered() {
            ui.painter().rect_filled(rect, radius, rgb(t.raised));
        }
        let glyph_colour = if muted {
            ink_muted()
        } else if glyph == TreeGlyph::Group {
            accent()
        } else {
            rgb(t.warning)
        };
        let glyph_centre = rect.left_center() + Vec2::new(t.space_1 + 5.0, 0.0);
        match glyph {
            TreeGlyph::Panel => {
                ui.painter().rect_filled(
                    Rect::from_center_size(glyph_centre, Vec2::new(10.0, 4.0)),
                    CornerRadius::same(1),
                    glyph_colour,
                );
            }
            TreeGlyph::Group => {
                ui.painter().rect_stroke(
                    Rect::from_center_size(glyph_centre, Vec2::splat(9.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.4_f32, glyph_colour),
                    egui::StrokeKind::Inside,
                );
            }
        }
        let colour = if muted {
            ink_muted()
        } else if active {
            ink()
        } else {
            ink_dim()
        };
        ui.painter().text(
            rect.left_center() + Vec2::new(t.space_1 + 15.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(t.font_label),
            colour,
        );
    }
    registry::publish(id, rect);
    response
}

// ---- Modes ---------------------------------------------------------------

/// The widths of a table's columns, as fractions of the row, in the order the
/// parts list fills them: name, length, width, thickness, count, area.
const TABLE_COLUMNS: [f32; 6] = [0.34, 0.12, 0.12, 0.12, 0.12, 0.18];

/// The rectangle of one column inside a row.
fn column_rect(rect: Rect, index: usize) -> Rect {
    let start: f32 = TABLE_COLUMNS.iter().take(index).sum();
    let width = TABLE_COLUMNS[index];
    Rect::from_min_size(
        Pos2::new(rect.left() + rect.width() * start, rect.top()),
        Vec2::new(rect.width() * width, rect.height()),
    )
}

/// A small chip (Current / Available / Planned), drawn with its right edge at
/// `right` and vertically centred on it.
pub fn badge(ui: &Ui, right: Pos2, label: &str, emphasised: bool) -> Rect {
    let t = Tokens::get();
    let text = label.to_uppercase();
    let colour = if emphasised { accent() } else { ink_muted() };
    let galley = ui
        .painter()
        .layout_no_wrap(text, FontId::proportional(t.font_micro), colour);
    let size = Vec2::new(
        galley.size().x + t.space_2 * 2.0,
        t.font_micro + t.space_1 * 2.0,
    );
    let rect = Rect::from_min_size(Pos2::new(right.x - size.x, right.y - size.y / 2.0), size);
    if ui.is_rect_visible(rect) {
        let fill = if emphasised {
            rgb(t.active)
        } else {
            rgb(t.field)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), fill);
        if !emphasised {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(t.radius_sm as u8),
                Stroke::new(1.0_f32, rgb(t.border)),
                egui::StrokeKind::Inside,
            );
        }
        ui.painter().galley(
            Pos2::new(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            colour,
        );
    }
    rect
}

/// The mode block at the ribbon's left edge: the current mode's name, the
/// "Mode" caption and a chevron. Painted straight into `rect`, so it spans the
/// whole ribbon band.
pub fn mode_block(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    name: &str,
    caption: &str,
    enabled: bool,
) -> Response {
    let t = Tokens::get();
    let response = ui.interact(rect, egui::Id::new(id), Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::ZERO, rgb(t.panel));
        if response.hovered() && enabled {
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, rgb(t.raised));
        }
        ui.painter().vline(
            rect.right() - 0.5,
            rect.y_range(),
            Stroke::new(1.0_f32, rgb(t.border)),
        );
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, rgb(t.border)),
        );
        let name_colour = if enabled { rgb(t.ink) } else { ink_muted() };
        ui.painter().text(
            Pos2::new(rect.left() + t.space_3, rect.center().y - t.space_1),
            Align2::LEFT_BOTTOM,
            name,
            FontId::proportional(t.font_title),
            name_colour,
        );
        let caption_galley = ui.painter().layout_no_wrap(
            caption.to_string(),
            FontId::proportional(t.font_small),
            ink_muted(),
        );
        let caption_left = rect.left() + t.space_3;
        let caption_top = rect.center().y + t.space_1;
        let caption_width = caption_galley.size().x;
        ui.painter().galley(
            Pos2::new(caption_left, caption_top),
            caption_galley,
            ink_muted(),
        );
        // A chevron after the caption, drawn rather than taken from a font.
        let centre = Pos2::new(
            caption_left + caption_width + t.space_2,
            caption_top + t.font_small * 0.55,
        );
        let arm = t.space_1;
        ui.painter().add(Shape::line(
            vec![
                Pos2::new(centre.x - arm, centre.y - arm / 2.0),
                Pos2::new(centre.x, centre.y + arm / 2.0),
                Pos2::new(centre.x + arm, centre.y - arm / 2.0),
            ],
            Stroke::new(1.2_f32, ink_muted()),
        ));
    }
    registry::publish(id, rect);
    response
}

/// One row of the mode dropdown: the mode's name and a badge, its one-line
/// description and the tabs it brings.
pub fn mode_row(
    ui: &mut Ui,
    id: &str,
    name: &str,
    description: &str,
    tabs: &str,
    current: bool,
    enabled: bool,
) -> Response {
    let t = Tokens::get();
    let height = t.control_h * 3.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    if ui.is_rect_visible(rect) {
        if current {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.active));
        } else if response.hovered() && enabled {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.raised));
        }
        let name_colour = if enabled || current {
            rgb(t.ink)
        } else {
            ink_muted()
        };
        ui.painter().text(
            Pos2::new(rect.left() + t.space_2, rect.top() + t.space_1),
            Align2::LEFT_TOP,
            name,
            FontId::proportional(t.font_title),
            name_colour,
        );
        let badge_label = if current {
            "Current"
        } else if enabled {
            "Available"
        } else {
            "Planned"
        };
        badge(
            ui,
            Pos2::new(
                rect.right() - t.space_2,
                rect.top() + t.space_2 + t.font_micro / 2.0,
            ),
            badge_label,
            current,
        );
        ui.painter().text(
            Pos2::new(
                rect.left() + t.space_2,
                rect.top() + t.control_h + t.space_1,
            ),
            Align2::LEFT_TOP,
            description,
            FontId::proportional(t.font_small),
            ink_muted(),
        );
        ui.painter().text(
            Pos2::new(
                rect.left() + t.space_2,
                rect.top() + t.control_h * 2.0 + t.space_1,
            ),
            Align2::LEFT_TOP,
            tabs,
            FontId::proportional(t.font_micro),
            ink_muted(),
        );
    }
    registry::publish(id, rect);
    response
}

/// The caption row of a table: one label per column, in `TABLE_COLUMNS` order.
pub fn table_header(ui: &mut Ui, cells: &[(&str, Align2)]) {
    let t = Tokens::get();
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), t.control_h), Sense::hover());
    if ui.is_rect_visible(rect) {
        for (index, (label, align)) in cells.iter().enumerate() {
            let column = column_rect(rect, index);
            let x = if *align == Align2::RIGHT_CENTER {
                column.right() - t.space_2
            } else {
                column.left() + t.space_2
            };
            ui.painter().text(
                Pos2::new(x, column.center().y),
                *align,
                label.to_uppercase(),
                FontId::proportional(t.font_micro),
                ink_muted(),
            );
        }
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0_f32, rgb(t.border)),
        );
    }
}

/// One row of a table: one cell per column, right-aligned for numbers.
pub fn table_row(ui: &mut Ui, id: &str, cells: &[(String, Align2)], selected: bool) -> Response {
    let t = Tokens::get();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), t.control_h), Sense::click());
    if ui.is_rect_visible(rect) {
        if selected {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(t.radius_sm as u8),
                rgb(t.accent_soft),
            );
        } else if response.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(t.radius_sm as u8), rgb(t.raised));
        }
        for (index, (label, align)) in cells.iter().enumerate() {
            let column = column_rect(rect, index);
            let x = if *align == Align2::RIGHT_CENTER {
                column.right() - t.space_2
            } else {
                column.left() + t.space_2
            };
            ui.painter().text(
                Pos2::new(x, column.center().y),
                *align,
                label,
                FontId::proportional(t.font_small),
                if selected { accent() } else { ink() },
            );
        }
    }
    registry::publish(id, rect);
    response
}
