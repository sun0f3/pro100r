//! The Inspector rail: the selected panel's properties, always on the right.
//!
//! The rail is read-only and mirrors the document; editing stays in the
//! PropertyManager modal, opened from the rail's "Edit Panel…" button. This
//! keeps one editing path (the modal owns the working copy and the pointer,
//! ADR-0006) while giving the selection a persistent home on the right.

use egui::{FontId, RichText, Ui};
use pro100r_core::decor;
use pro100r_core::document::Material;
use pro100r_core::theme::Tokens;

use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, rgb, widgets, Surface};

/// Paints the Inspector rail for the current selection.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    if chrome.inspector == egui::Rect::ZERO {
        return;
    }
    let tokens = Tokens::get();
    let mut edit = false;
    frame::area(ui, "inspector", chrome.inspector, Surface::Panel, |ui| {
        ui.vertical(|ui| {
            widgets::panel_header(ui, "inspector-header", "Inspector");
            ui.add_space(tokens.space_2);
            let selected = root.state.selected_indices();
            let Some(primary) = selected.last().copied() else {
                widgets::muted(ui, "Select a panel in the tree or the viewport.");
                return;
            };
            let Some(panel) = root.state.engine.panel(primary).cloned() else {
                return;
            };
            let name = panel
                .name
                .clone()
                .unwrap_or_else(|| panel.generated_name(primary));
            let material = if panel.material == Material::Mdf {
                "MDF"
            } else {
                "Chipboard"
            };
            let subtitle = if selected.len() > 1 {
                format!("{material} · {} panels selected", selected.len())
            } else {
                format!("{material} · {:.1} mm", panel.thickness)
            };

            frame::rail_card(ui, "inspector-identity", |ui| {
                ui.horizontal(|ui| {
                    widgets::swatch(
                        ui,
                        "inspector-swatch",
                        egui::Color32::from_rgb(panel.color[0], panel.color[1], panel.color[2]),
                        false,
                    );
                    ui.add_space(tokens.space_1);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(name)
                                .size(tokens.font_body)
                                .color(rgb(tokens.ink)),
                        );
                        widgets::muted(ui, &subtitle);
                    });
                });
            });

            ui.add_space(tokens.space_3);
            widgets::section_label(ui, "Dimensions & Geometry");
            ui.add_space(tokens.space_1);
            frame::rail_card(ui, "inspector-dimensions", |ui| {
                readout(ui, "Length", &format!("{:.0} mm", panel.length), &tokens);
                readout(ui, "Width", &format!("{:.0} mm", panel.width), &tokens);
                readout(
                    ui,
                    "Thickness",
                    &format!("{:.1} mm", panel.thickness),
                    &tokens,
                );
                readout(
                    ui,
                    "Position",
                    &format!(
                        "{:.0}, {:.0}, {:.0}",
                        panel.position.x, panel.position.y, panel.position.z
                    ),
                    &tokens,
                );
            });

            ui.add_space(tokens.space_3);
            widgets::section_label(ui, "Material & Core");
            ui.add_space(tokens.space_1);
            frame::rail_card(ui, "inspector-material", |ui| {
                readout(ui, "Material", material, &tokens);
                readout(
                    ui,
                    "Decor",
                    if panel.decor == decor::WOOD {
                        "Wood"
                    } else {
                        "Flat"
                    },
                    &tokens,
                );
                readout(
                    ui,
                    "Colour",
                    &format!(
                        "#{:02X}{:02X}{:02X}",
                        panel.color[0], panel.color[1], panel.color[2]
                    ),
                    &tokens,
                );
            });

            ui.add_space(tokens.space_3);
            if widgets::primary_button_sized(
                ui,
                "inspector-edit",
                "Edit Panel…",
                true,
                ui.available_width(),
            )
            .clicked()
            {
                edit = true;
            }
        });
    });
    if edit {
        root.open_settings();
    }
}

/// One label/value row with the value right-aligned in monospace.
fn readout(ui: &mut Ui, label: &str, value: &str, tokens: &Tokens) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .size(tokens.font_small)
                .color(rgb(tokens.ink_muted)),
        );
        let font = FontId::monospace(tokens.font_label);
        let width = ui
            .painter()
            .layout_no_wrap(value.to_owned(), font.clone(), rgb(tokens.ink))
            .size()
            .x;
        let gap = (ui.available_width() - width).max(tokens.space_2);
        ui.add_space(gap);
        ui.label(RichText::new(value).font(font).color(rgb(tokens.ink)));
    });
}
