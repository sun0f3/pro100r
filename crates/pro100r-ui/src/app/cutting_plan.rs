//! The Cutting screen: the parts laid out on sheets of stock, and how much of
//! those sheets the parts use.
//!
//! Read-only for the project's geometry: the four fields on the strip change
//! the sheet format, which is a stock setting saved with the project and kept
//! out of the undo history. Everything else is painting: the plan itself is a
//! pure function of the project and that format, cached by a signature so a
//! frame never re-nests hundreds of parts.

use egui::{Align2, CornerRadius, Pos2, Rect, Sense, Ui, Vec2};
use pro100r_core::cutting::{self, CuttingPlan, SheetFormat};
use pro100r_core::document::Project;
use pro100r_core::report::panel_display_name;
use pro100r_core::theme::Tokens;

use crate::app::shell::RootView;
use crate::ui_kit::{frame, ink_muted, registry, rgb, widgets, Surface};

/// The four fields of the sheet format, as typed.
pub struct FormatDraft {
    pub length: String,
    pub width: String,
    pub kerf: String,
    pub trim: String,
}

impl FormatDraft {
    /// The draft of a format, in whole millimetres.
    pub fn from_format(format: SheetFormat) -> Self {
        Self {
            length: format!("{:.0}", format.length),
            width: format!("{:.0}", format.width),
            kerf: format!("{:.0}", format.kerf),
            trim: format!("{:.0}", format.trim),
        }
    }

    /// The format the fields spell, or `None` while they do not spell one.
    /// A too-small sheet still parses: the plan then reports what does not fit
    /// instead of the field silently keeping an older value.
    pub fn parse(&self) -> Option<SheetFormat> {
        let length = self.length.trim().parse::<f64>().ok()?;
        let width = self.width.trim().parse::<f64>().ok()?;
        let kerf = self.kerf.trim().parse::<f64>().ok()?;
        let trim = self.trim.trim().parse::<f64>().ok()?;
        if !length.is_finite() || !width.is_finite() || !kerf.is_finite() || !trim.is_finite() {
            return None;
        }
        if length < 0.0 || width < 0.0 || kerf < 0.0 || trim < 0.0 {
            return None;
        }
        Some(SheetFormat {
            length,
            width,
            kerf,
            trim,
        })
    }
}

/// Applies what the strip's fields spell, if they spell a usable-enough
/// format and it differs from the project's.
fn apply_draft(state: &mut crate::app::AppState) {
    let Some(format) = state.format_draft.as_ref().and_then(FormatDraft::parse) else {
        return;
    };
    if format != state.engine.project().sheet {
        state.engine.set_sheet_format(format);
    }
}

/// Paints the Cutting screen into `rect`.
pub fn show(root: &mut RootView, ui: &mut Ui, rect: Rect) {
    let t = Tokens::get();
    let state = &mut root.state;
    apply_draft(state);

    let format = state.engine.project().sheet;
    let signature = cutting::plan_signature(state.engine.project(), &format);
    let fresh = !matches!(state.cutting_cache, Some((cached, _)) if cached == signature);
    if fresh {
        let plan = cutting::plan(state.engine.project(), &format);
        state.cutting_cache = Some((signature, plan));
    }
    let plan = match &state.cutting_cache {
        Some((_, plan)) => plan.clone(),
        None => CuttingPlan::default(),
    };

    let mut draft = state
        .format_draft
        .take()
        .unwrap_or_else(|| FormatDraft::from_format(format));
    let mut picked = None;
    let reset_scroll = std::mem::take(&mut state.reset_scroll);
    let project = state.engine.project();

    frame::area(ui, "cutting-plan", rect, Surface::Panel, |ui| {
        ui.add_space(t.space_2);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Cutting");
            ui.add_space(t.space_3);
            field(
                ui,
                "Sheet length",
                "cutting-format-length",
                &mut draft.length,
            );
            field(ui, "width", "cutting-format-width", &mut draft.width);
            field(ui, "Kerf", "cutting-format-kerf", &mut draft.kerf);
            field(ui, "Trim", "cutting-format-trim", &mut draft.trim);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(t.space_2);
                widgets::muted(ui, &summary(&plan));
            });
        });
        ui.add_space(t.space_2);

        if project.panels.is_empty() {
            widgets::muted(ui, "No panels to cut");
            return;
        }

        // The panels that fit nowhere are the answer to "why is a part
        // missing", so they sit above the sheets, inside the content area.
        if !plan.unplaced.is_empty() {
            unplaced_card(ui, &plan, project);
            ui.add_space(t.space_2);
        }

        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if reset_scroll {
            scroll = scroll.scroll_offset(Vec2::ZERO);
        }
        let mut part_index = 0;
        scroll.show(ui, |ui| {
            for (index, sheet) in plan.sheets.iter().enumerate() {
                draw_sheet(
                    ui,
                    index,
                    sheet,
                    &format,
                    project,
                    &mut part_index,
                    &mut picked,
                );
                ui.add_space(t.space_2);
            }
        });
    });

    state.format_draft = Some(draft);
    if let Some(index) = picked {
        state.select_many(&[index]);
    }
}

/// One labelled numeric field of the strip.
fn field(ui: &mut Ui, label: &str, id: &str, buffer: &mut String) {
    let t = Tokens::get();
    widgets::muted(ui, label);
    widgets::text_field_mono(ui, id, buffer, true, t.control_h * 2.6);
    ui.add_space(t.space_2);
}

/// The strip's one-line summary.
fn summary(plan: &CuttingPlan) -> String {
    if plan.sheets.is_empty() {
        if plan.unplaced.is_empty() {
            return "Nothing to cut".to_string();
        }
        return format!("{} parts do not fit this sheet format", plan.unplaced.len());
    }
    let waste = (plan.sheets_m2 - plan.used_m2).max(0.0);
    format!(
        "{} sheets · {:.1}% used · {:.2} m² waste",
        plan.sheets.len(),
        plan.utilization * 100.0,
        waste
    )
}

/// One sheet drawn to scale, with its parts.
fn draw_sheet(
    ui: &mut Ui,
    index: usize,
    sheet: &cutting::SheetPlan,
    format: &SheetFormat,
    project: &Project,
    part_index: &mut usize,
    picked: &mut Option<usize>,
) {
    let t = Tokens::get();
    let available = (ui.available_width() - t.space_2).max(160.0);
    let scale = (available / format.length as f32)
        .min(420.0 / (format.width as f32).max(1.0))
        .max(0.02);
    let size = Vec2::new(format.length as f32 * scale, format.width as f32 * scale);
    let (card, _) = ui.allocate_exact_size(
        Vec2::new(size.x + t.space_2 * 2.0, size.y + t.control_h + t.space_2),
        Sense::hover(),
    );
    registry::publish(format!("cutting-sheet-{index}"), card);

    let used = sheet.used_m2 / (format.length * format.width / 1e6).max(1e-9);
    ui.painter().text(
        Pos2::new(card.left() + t.space_2, card.top()),
        Align2::LEFT_TOP,
        format!("Sheet {} · {:.1}% used", index + 1, used * 100.0),
        egui::FontId::proportional(t.font_small),
        ink_muted(),
    );

    let sheet_rect = Rect::from_min_size(
        Pos2::new(card.left() + t.space_2, card.top() + t.control_h),
        size,
    );
    ui.painter()
        .rect_filled(sheet_rect, CornerRadius::same(2), rgb(t.field));
    ui.painter().rect_stroke(
        sheet_rect,
        CornerRadius::same(2),
        egui::Stroke::new(1.0_f32, rgb(t.border)),
        egui::StrokeKind::Inside,
    );

    let trim = Pos2::new(
        sheet_rect.left() + (format.trim as f32 * scale),
        sheet_rect.top() + (format.trim as f32 * scale),
    );
    for placement in &sheet.placements {
        let rect = Rect::from_min_size(
            Pos2::new(
                trim.x + placement.x as f32 * scale,
                trim.y + placement.y as f32 * scale,
            ),
            Vec2::new(
                placement.length as f32 * scale,
                placement.width as f32 * scale,
            ),
        );
        // One running number across every sheet: two sheets both starting at
        // zero would hand egui the same widget id twice in one frame.
        let id = format!("cutting-part-{part_index}");
        *part_index += 1;
        let response = ui.interact(rect, egui::Id::new(&id), Sense::click());
        let panel = project.panels.get(placement.part);
        let fill = panel
            .map(|panel| egui::Color32::from_rgb(panel.color[0], panel.color[1], panel.color[2]))
            .unwrap_or_else(|| rgb(t.raised));
        ui.painter().rect_filled(rect, CornerRadius::same(1), fill);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(1),
            egui::Stroke::new(1.0_f32, rgb(t.border_strong)),
            egui::StrokeKind::Inside,
        );
        if response.hovered() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(1),
                egui::Stroke::new(1.5_f32, rgb(t.accent)),
                egui::StrokeKind::Inside,
            );
        }
        if rect.width() >= 60.0 && rect.height() >= 14.0 {
            if let Some(panel) = panel {
                let name = panel_display_name(panel, placement.part);
                ui.painter().text(
                    Pos2::new(rect.left() + 4.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    egui::FontId::proportional(t.font_micro),
                    rgb(t.ink),
                );
            }
        }
        registry::publish(id, rect);
        if response.clicked() {
            *picked = Some(placement.part);
        }
    }
}

/// The card that names the parts no sheet can hold.
fn unplaced_card(ui: &mut Ui, plan: &CuttingPlan, project: &Project) {
    let t = Tokens::get();
    frame::card(ui, "cutting-unplaced", |ui| {
        widgets::body(
            ui,
            &format!("{} parts do not fit the sheet", plan.unplaced.len()),
        );
        for index in &plan.unplaced {
            if let Some(panel) = project.panels.get(*index) {
                widgets::muted(
                    ui,
                    &format!(
                        "{} · {:.0} × {:.0} mm",
                        panel_display_name(panel, *index),
                        panel.length,
                        panel.width
                    ),
                );
            }
        }
        ui.add_space(t.space_1);
    });
}
