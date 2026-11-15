//! The PropertyManager: the selected panel's properties.
//!
//! A CAD workbench edits a selected entity's properties in a panel that takes
//! over the left column while the edit lasts. Here the same content is a modal
//! card: ADR-0006 stands — a dialog owns the pointer, so a click on a field
//! never selects the panel behind it.
//!
//! The working copy is validated only on confirm: an invalid dimension keeps
//! the card open and the document untouched.

use egui::{Context, Ui};
use pro100r_core::decor::{self, FLAT, WOOD};
use pro100r_core::document::{Material, Panel};
use pro100r_core::theme::{Tokens, MATERIAL_SWATCHES};

use crate::app::shell::RootView;
use crate::ui_kit::{frame, registry, rgb, widgets};

/// A field the PropertyManager edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsField {
    Length,
    Width,
    Thickness,
    Name,
}

/// The PropertyManager's editable copy. The panel in the document is untouched
/// until the user confirms.
pub struct PanelSettingsState {
    /// The working copy the user edits.
    pub panel: Panel,
    /// The typed text of the length field.
    pub length: String,
    /// The typed text of the width field.
    pub width: String,
    /// The typed text of the thickness field.
    pub thickness: String,
    /// The typed text of the optional name.
    pub name: String,
}

impl PanelSettingsState {
    /// A working copy of the panel's current state: every field is prefilled
    /// with its value.
    pub fn from_panel(panel: &Panel) -> Self {
        Self {
            panel: panel.clone(),
            length: format!("{:.0}", panel.length),
            width: format!("{:.0}", panel.width),
            thickness: format!("{:.0}", panel.thickness),
            name: panel.name.clone().unwrap_or_default(),
        }
    }

    /// Whether `field` can be edited: a numeric field requires its dimension
    /// lock to be off; the name is always editable.
    pub fn editable(&self, field: SettingsField) -> bool {
        match field {
            SettingsField::Length => !self.panel.locks.length,
            SettingsField::Width => !self.panel.locks.width,
            SettingsField::Thickness => !self.panel.locks.thickness,
            SettingsField::Name => true,
        }
    }

    /// Parses a positive dimension from typed text. A comma is a decimal
    /// point; anything else that is not a positive finite number is rejected.
    pub fn parse_dimension(text: &str) -> Option<f64> {
        let value: f64 = text.trim().replace(',', ".").parse().ok()?;
        (value.is_finite() && value > 0.0).then_some(value)
    }

    /// The edited panel, or `None` when any field is invalid (a non-positive
    /// or unparseable dimension). This is the single validation point: confirm
    /// applies the result and does nothing when it is `None`.
    pub fn apply(&self) -> Option<Panel> {
        let mut panel = self.panel.clone();
        panel.length = Self::parse_dimension(&self.length)?;
        panel.width = Self::parse_dimension(&self.width)?;
        panel.thickness = Self::parse_dimension(&self.thickness)?;
        let name = self.name.trim();
        panel.name = if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
        Some(panel)
    }

    /// The text shown in the value cell of `field`.
    pub fn display(&self, field: SettingsField) -> String {
        match field {
            SettingsField::Length => self.length.clone(),
            SettingsField::Width => self.width.clone(),
            SettingsField::Thickness => self.thickness.clone(),
            SettingsField::Name => self.name.clone(),
        }
    }
}

/// Paints the PropertyManager card and applies its decision.
pub fn show(root: &mut RootView, ctx: &Context) {
    if root.state.settings.is_none() {
        return;
    }
    let tokens = Tokens::get();
    let mut settings = root.state.settings.take().expect("checked above");
    let mut decision = None;

    let (_, dismissed) = frame::dialog(ctx, "property-manager", 520.0, |ui| {
        let material = if settings.panel.material == Material::Mdf {
            "MDF"
        } else {
            "Chipboard"
        };
        widgets::heading(ui, "Panel Settings");
        widgets::muted(
            ui,
            &format!(
                "{material} · {:.1} mm · {:.0} × {:.0} mm",
                settings.panel.thickness, settings.panel.length, settings.panel.width
            ),
        );
        ui.add_space(tokens.space_3);

        widgets::section_label(ui, "Dimensions & Geometry");
        ui.add_space(tokens.space_1);
        frame::card(ui, "settings-dimensions", |ui| {
            dimension_row(ui, &mut settings, SettingsField::Length, "Length");
            dimension_row(ui, &mut settings, SettingsField::Width, "Width");
            dimension_row(ui, &mut settings, SettingsField::Thickness, "Thickness");
            name_row(ui, &mut settings);
        });

        ui.add_space(tokens.space_3);
        widgets::section_label(ui, "Material & Core");
        ui.add_space(tokens.space_1);
        frame::card(ui, "settings-material", |ui| {
            material_row(ui, &mut settings);
            ui.add_space(tokens.space_1);
            swatch_row(ui, &mut settings);
            ui.add_space(tokens.space_1);
            decor_row(ui, &mut settings);
        });

        ui.add_space(tokens.space_3);
        widgets::hairline(ui);
        ui.add_space(tokens.space_1);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::primary_button(ui, "settings-ok", "OK", true).clicked() {
                    decision = Some(true);
                }
                if widgets::button(ui, "settings-cancel", "Cancel", true, false).clicked() {
                    decision = Some(false);
                }
            });
        });
    });

    if dismissed && decision.is_none() {
        decision = Some(false);
    }
    match decision {
        Some(true) => {
            root.state.settings = Some(settings);
            root.confirm_settings();
        }
        Some(false) => root.cancel_settings(),
        None => root.state.settings = Some(settings),
    }
}

/// A muted field label at the left of a form row.
fn field_label(ui: &mut Ui, label: &str) {
    let t = Tokens::get();
    ui.add_sized(
        [96.0, t.control_h],
        egui::Label::new(
            egui::RichText::new(label)
                .size(t.font_label)
                .color(rgb(t.ink_muted)),
        ),
    );
}

/// One dimension row: label, editable value, and a lock toggle.
fn dimension_row(
    ui: &mut Ui,
    settings: &mut PanelSettingsState,
    field: SettingsField,
    label: &str,
) {
    let editable = settings.editable(field);
    ui.horizontal(|ui| {
        field_label(ui, label);
        let id = format!("value-{label}");
        let buffer = match field {
            SettingsField::Length => &mut settings.length,
            SettingsField::Width => &mut settings.width,
            SettingsField::Thickness => &mut settings.thickness,
            SettingsField::Name => &mut settings.name,
        };
        widgets::text_field_mono(ui, &id, buffer, editable, 130.0);
        let lock_id = format!("lock-{label}");
        if widgets::lock_toggle(ui, &lock_id, !editable).clicked() {
            match field {
                SettingsField::Length => settings.panel.locks.length = !settings.panel.locks.length,
                SettingsField::Width => settings.panel.locks.width = !settings.panel.locks.width,
                SettingsField::Thickness => {
                    settings.panel.locks.thickness = !settings.panel.locks.thickness
                }
                SettingsField::Name => {}
            }
        }
    });
}

/// The optional name row.
fn name_row(ui: &mut Ui, settings: &mut PanelSettingsState) {
    ui.horizontal(|ui| {
        field_label(ui, "Name");
        let id = "value-Name";
        widgets::text_field(ui, id, &mut settings.name, true, 300.0);
    });
}

/// The material selector: chipboard or MDF.
fn material_row(ui: &mut Ui, settings: &mut PanelSettingsState) {
    ui.horizontal(|ui| {
        field_label(ui, "Material");
        let current = settings.panel.material;
        if widgets::button(
            ui,
            "material-Chipboard",
            "Chipboard",
            true,
            current == Material::Chipboard,
        )
        .clicked()
        {
            settings.panel.material = Material::Chipboard;
        }
        if widgets::button(ui, "material-MDF", "MDF", true, current == Material::Mdf).clicked() {
            settings.panel.material = Material::Mdf;
        }
    });
}

/// The built-in decor palette: flat or the procedural wood, whose preview is
/// generated from the same bytes the GPU uploads and tinted by the panel colour.
fn decor_row(ui: &mut Ui, settings: &mut PanelSettingsState) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        field_label(ui, "Decor");
        if widgets::button(ui, "decor-flat", "Flat", true, settings.panel.decor == FLAT).clicked() {
            settings.panel.decor = FLAT;
        }

        let size = egui::vec2(64.0, 32.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let bytes = decor::wood_texture_at(64);
        let image = egui::ColorImage::from_rgba_unmultiplied([64, 64], &bytes);
        let texture =
            ui.ctx()
                .load_texture("decor-wood-preview", image, egui::TextureOptions::LINEAR);
        let tint = egui::Color32::from_rgb(
            settings.panel.color[0],
            settings.panel.color[1],
            settings.panel.color[2],
        );
        ui.painter().image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            tint,
        );
        let selected = settings.panel.decor == WOOD;
        let stroke = if selected {
            egui::Stroke::new(2.0_f32, crate::ui_kit::highlight())
        } else {
            egui::Stroke::new(1.0_f32, crate::ui_kit::rgb(t.border))
        };
        ui.painter().rect_stroke(
            rect,
            egui::CornerRadius::same(t.radius_sm as u8),
            stroke,
            egui::StrokeKind::Inside,
        );
        registry::publish("decor-wood", rect);
        if response.on_hover_text("Wood").clicked() {
            settings.panel.decor = WOOD;
        }
    });
}

/// The colour swatches for the panel's material colour.
fn swatch_row(ui: &mut Ui, settings: &mut PanelSettingsState) {
    ui.horizontal(|ui| {
        field_label(ui, "Colour");
        for colour in MATERIAL_SWATCHES {
            let rgb = [
                ((colour >> 16) & 0xff) as u8,
                ((colour >> 8) & 0xff) as u8,
                (colour & 0xff) as u8,
            ];
            let id = format!("swatch-{colour:06x}");
            let selected = settings.panel.color == rgb;
            if widgets::swatch(ui, &id, crate::ui_kit::rgb(colour), selected).clicked() {
                settings.panel.color = rgb;
            }
        }
    });
}
