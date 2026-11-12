//! Frames and placement: the only constructors of surface chrome.
//!
//! A component never paints its own background or chooses its own position on
//! the window. The shell's layout computes the rectangle, this module draws the
//! surface's chrome and hands the component a padded content area.

use egui::{Context, CornerRadius, Frame, Id, Margin, Order, Pos2, Rect, Stroke, StrokeKind, Ui};
use pro100r_core::theme::Tokens;

use super::{registry, rgba, Surface};

/// The frame a surface draws its content in: fill, border, radius and inner
/// padding, all from the theme.
pub fn surface_frame(surface: Surface) -> Frame {
    let mut frame = Frame::new()
        .fill(surface.fill())
        .inner_margin(Margin::same(surface.margin() as i8))
        .corner_radius(CornerRadius::same(surface.radius() as u8));
    if let Some(border) = surface.border() {
        frame = frame.stroke(Stroke::new(1.0_f32, border));
    }
    frame
}

/// Draws a docker at `rect` and runs its content in the padded inner
/// rectangle.
///
/// The rectangle comes from the shell's layout, so the scene can be fitted to
/// the free area before anything is laid out — the dockers hang over the scene
/// instead of taking rows out of it (ADR-0001). The exact rectangle is
/// published under `id`, so a component can be measured by name.
pub fn area<R>(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    surface: Surface,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    paint_surface(ui, rect, surface);
    let inner = rect.shrink(surface.margin());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min))
            .id_salt(id),
    );
    let value = add(&mut child);
    registry::publish(id, rect);
    value
}

/// Paints a surface's background and border at `rect`.
fn paint_surface(ui: &Ui, rect: Rect, surface: Surface) {
    let radius = CornerRadius::same(surface.radius() as u8);
    ui.painter().rect_filled(rect, radius, surface.fill());
    if let Some(border) = surface.border() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
    }
}

/// Opens a modal card centred over the window.
///
/// The modal owns a backdrop that blocks pointer input to everything behind it,
/// so a dialog field never selects the panel underneath (ADR-0006). Returns the
/// content's value and whether the user dismissed the dialog by clicking the
/// backdrop.
pub fn dialog<R>(ctx: &Context, id: &str, width: f32, add: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
    let t = Tokens::get();
    let modal = egui::Modal::new(Id::new(id))
        .frame(surface_frame(Surface::Dialog))
        .backdrop_color(rgba(t.overlay))
        .show(ctx, |ui| {
            ui.set_width(width);
            add(ui)
        });
    registry::publish(id, modal.response.rect);
    (modal.inner, modal.backdrop_response.clicked())
}

/// Opens a drop-down card at `pos`. The card is painted in the foreground, so
/// it is never covered by a docker.
pub fn popup<R>(ui: &mut Ui, id: &str, pos: Pos2, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let ctx = ui.ctx().clone();
    let response = egui::Area::new(Id::new(id))
        .fixed_pos(pos)
        .order(Order::Foreground)
        .constrain(false)
        .fade_in(false)
        .show(&ctx, |ui| {
            ui.set_width(width);
            surface_frame(Surface::Popup).show(ui, add).inner
        });
    registry::publish(id, response.response.rect);
    response.inner
}
