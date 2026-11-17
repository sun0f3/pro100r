//! The List screen: every part of the project, grouped by the stock it is cut
//! from, with counts and areas.
//!
//! Read-only. A row stands for every panel of the same stock, name and size, so
//! five identical shelves are one line with a count of five; clicking it
//! selects all of them, which is the same selection the Design mode shows.
//! The filter narrows the list by the name a person sees, and the totals cover
//! what is left.

use std::collections::BTreeSet;

use egui::{Align2, Rect, Ui, Vec2};
use pro100r_core::report::parts_report;
use pro100r_core::theme::Tokens;

use crate::app::shell::RootView;
use crate::ui_kit::{frame, registry, widgets, Surface};

/// A millimetre value: whole millimetres when it is whole, one decimal
/// otherwise.
fn mm(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// Paints the parts list into `rect`.
pub fn show(root: &mut RootView, ui: &mut Ui, rect: Rect) {
    let t = Tokens::get();
    let state = &mut root.state;
    let report = parts_report(state.engine.project(), &state.parts_filter);
    state.parts_summary = Some(report.summary());

    let selected: BTreeSet<usize> = state.selected_indices().into_iter().collect();
    let filtered = !state.parts_filter.trim().is_empty();
    let mut toggle_group = None;
    let mut pick = None;
    let reset_scroll = std::mem::take(&mut state.reset_scroll);

    frame::area(ui, "parts-list", rect, Surface::Panel, |ui| {
        ui.add_space(t.space_2);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Parts");
            ui.add_space(t.space_3);
            widgets::text_field_hint(
                ui,
                "parts-filter",
                &mut state.parts_filter,
                true,
                220.0,
                "Filter by name",
            );
            if filtered {
                widgets::muted(
                    ui,
                    &format!(
                        "{} of {} parts",
                        report.panel_count, report.project_panel_count
                    ),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(t.space_2);
                widgets::muted(
                    ui,
                    &format!("{} parts · {:.2} m²", report.panel_count, report.area_m2),
                );
            });
        });
        ui.add_space(t.space_2);
        widgets::table_header(
            ui,
            &[
                ("Part", Align2::LEFT_CENTER),
                ("Length", Align2::RIGHT_CENTER),
                ("Width", Align2::RIGHT_CENTER),
                ("Thick", Align2::RIGHT_CENTER),
                ("Qty", Align2::RIGHT_CENTER),
                ("Area m²", Align2::RIGHT_CENTER),
            ],
        );

        let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if reset_scroll {
            scroll = scroll.scroll_offset(Vec2::ZERO);
        }
        scroll.show(ui, |ui| {
            if report.groups.is_empty() {
                widgets::muted(
                    ui,
                    if filtered {
                        "No parts match the filter"
                    } else {
                        "No panels yet"
                    },
                );
                return;
            }
            let mut row_index = 0;
            for (group_index, group) in report.groups.iter().enumerate() {
                let open = !state.collapsed_stocks.contains(&group.key);
                let header = ui.horizontal(|ui| {
                    let disclosure_id = format!("parts-disclosure-{group_index}");
                    if widgets::disclosure(ui, &disclosure_id, open).clicked() {
                        toggle_group = Some(group.key);
                    }
                    widgets::body(ui, &group.key.label());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::muted(
                            ui,
                            &format!("{} pcs · {:.2} m²", group.count, group.area_m2),
                        );
                    });
                });
                registry::publish(format!("parts-group-{group_index}"), header.response.rect);
                if !open {
                    continue;
                }
                for row in &group.rows {
                    let is_selected = row.indices.iter().all(|index| selected.contains(index));
                    let cells = [
                        (row.name.clone(), Align2::LEFT_CENTER),
                        (mm(row.length), Align2::RIGHT_CENTER),
                        (mm(row.width), Align2::RIGHT_CENTER),
                        (mm(row.thickness), Align2::RIGHT_CENTER),
                        (format!("{}", row.count), Align2::RIGHT_CENTER),
                        (format!("{:.2}", row.area_m2), Align2::RIGHT_CENTER),
                    ];
                    let response = widgets::table_row(
                        ui,
                        &format!("parts-row-{row_index}"),
                        &cells,
                        is_selected,
                    );
                    if response.clicked() {
                        pick = Some(row.indices.clone());
                    }
                    row_index += 1;
                }
                ui.add_space(t.space_1);
            }
        });
    });

    if let Some(key) = toggle_group {
        if !root.state.collapsed_stocks.remove(&key) {
            root.state.collapsed_stocks.insert(key);
        }
    }
    if let Some(indices) = pick {
        root.state.select_many(&indices);
    }
}
