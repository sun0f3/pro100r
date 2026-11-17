//! The parts list: every panel of the project grouped by the stock it is cut
//! from.
//!
//! Headless by design: no toolkit, no state, no I/O. The List mode of the
//! workbench paints what this module computes, and the whole module is a pure
//! function of the project plus a name filter.
//!
//! A **stock** is what one sheet of material is bought as: the material, the
//! colour, the decor and the thickness. Panels that differ in any of those are
//! cut from different sheets, so they never share a group. Panels with the same
//! typed name and size collapse into one row with a count; unnamed panels
//! collapse together too, but a typed name is part of the row's identity.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::document::{Material, Panel, Project};

/// The stock a panel is cut from: material, colour, decor and thickness.
///
/// Thickness is stored in tenths of a millimetre so the key is exact and
/// orderable — two panels 16.0 and 16.04 mm thick are the same stock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StockKey {
    pub material: Material,
    pub color: [u8; 3],
    pub decor: u8,
    pub thickness_tenths: u32,
}

impl StockKey {
    /// A human label, e.g. `Chipboard · 16 mm · #d2b48c · wood`.
    pub fn label(&self) -> String {
        let mut label = format!(
            "{} · {} mm · {}",
            self.material.label(),
            self.thickness_tenths as f64 / 10.0,
            hex(self.color),
        );
        if self.decor == crate::decor::WOOD {
            label.push_str(" · wood");
        }
        label
    }
}

/// One row of the list: every panel of the same stock, name and size.
#[derive(Clone, Debug, PartialEq)]
pub struct PartRow {
    /// The display name: the typed one, or `Panel N` for an unnamed panel.
    pub name: String,
    pub length: f64,
    pub width: f64,
    pub thickness: f64,
    /// How many panels of the project this row stands for.
    pub count: usize,
    /// The rows' total area in m²: the part's area times its count.
    pub area_m2: f64,
    /// The panels' indices, in document order.
    pub indices: Vec<usize>,
}

impl PartRow {
    /// The area of one part of this row, in m². Rows are listed largest part
    /// first, which is this value, not [`PartRow::area_m2`].
    pub fn part_area_m2(&self) -> f64 {
        self.length * self.width / 1e6
    }
}

/// One stock's worth of rows, with its totals.
#[derive(Clone, Debug, PartialEq)]
pub struct StockGroup {
    pub key: StockKey,
    pub rows: Vec<PartRow>,
    /// How many panels the group stands for.
    pub count: usize,
    /// The group's total area in m².
    pub area_m2: f64,
}

/// The whole parts list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartsReport {
    pub groups: Vec<StockGroup>,
    /// How many panels are visible under the filter.
    pub panel_count: usize,
    /// How many panels the project has, filter or not.
    pub project_panel_count: usize,
    /// The visible panels' total area in m².
    pub area_m2: f64,
}

/// The numbers the status bar shows without walking the report again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PartsSummary {
    pub visible: usize,
    pub total: usize,
    pub groups: usize,
    pub area_m2: f64,
}

impl PartsReport {
    pub fn summary(&self) -> PartsSummary {
        PartsSummary {
            visible: self.panel_count,
            total: self.project_panel_count,
            groups: self.groups.len(),
            area_m2: self.area_m2,
        }
    }
}

/// The stock a panel is cut from.
pub fn stock_key(panel: &Panel) -> StockKey {
    StockKey {
        material: panel.material,
        color: panel.color,
        decor: panel.decor,
        thickness_tenths: (panel.thickness * 10.0).round().max(0.0) as u32,
    }
}

/// The name a person sees for a panel: the typed one, or the generated
/// `Panel N` (1-based) that the tree, the inspector and the status bar use.
pub fn panel_display_name(panel: &Panel, index: usize) -> String {
    panel
        .name
        .clone()
        .unwrap_or_else(|| panel.generated_name(index))
}

/// The parts list of `project`, filtered by a case-insensitive name substring.
///
/// An empty filter keeps everything. The totals cover only what is kept, so a
/// filtered screen never claims the whole project's area.
pub fn parts_report(project: &Project, filter: &str) -> PartsReport {
    let needle = filter.trim().to_lowercase();

    let mut stocks: BTreeMap<StockKey, Vec<usize>> = BTreeMap::new();
    for (index, panel) in project.panels.iter().enumerate() {
        if !needle.is_empty() {
            let name = panel_display_name(panel, index).to_lowercase();
            if !name.contains(&needle) {
                continue;
            }
        }
        stocks.entry(stock_key(panel)).or_default().push(index);
    }

    let mut groups = Vec::with_capacity(stocks.len());
    let mut area_m2 = 0.0;
    let mut panel_count = 0;
    for (key, indices) in stocks {
        let mut rows: BTreeMap<(Option<String>, i64, i64), Vec<usize>> = BTreeMap::new();
        for index in &indices {
            let panel = &project.panels[*index];
            rows.entry((
                panel.name.clone(),
                tenths(panel.length),
                tenths(panel.width),
            ))
            .or_default()
            .push(*index);
        }

        let mut row_list: Vec<PartRow> = rows
            .into_iter()
            .map(|((name, length, width), indices)| {
                let first = &project.panels[indices[0]];
                PartRow {
                    name: name.unwrap_or_else(|| first.generated_name(indices[0])),
                    length: length as f64 / 10.0,
                    width: width as f64 / 10.0,
                    thickness: first.thickness,
                    count: indices.len(),
                    area_m2: indices
                        .iter()
                        .map(|index| panel_area(&project.panels[*index]))
                        .sum(),
                    indices,
                }
            })
            .collect();
        row_list.sort_by(|a, b| {
            b.part_area_m2()
                .partial_cmp(&a.part_area_m2())
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.name.cmp(&b.name))
        });

        let count = indices.len();
        let group_area: f64 = row_list.iter().map(|row| row.area_m2).sum();
        panel_count += count;
        area_m2 += group_area;
        groups.push(StockGroup {
            key,
            rows: row_list,
            count,
            area_m2: group_area,
        });
    }

    PartsReport {
        groups,
        panel_count,
        project_panel_count: project.panels.len(),
        area_m2,
    }
}

/// A panel's area in m².
fn panel_area(panel: &Panel) -> f64 {
    panel.length * panel.width / 1e6
}

/// A millimetre value in exact tenths, so groups and rows compare exactly.
fn tenths(value: f64) -> i64 {
    (value * 10.0).round() as i64
}

fn hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

#[cfg(test)]
mod tests {
    use crate::document::{Orientation, Panel, Project, Room};
    use crate::geometry::Vec3;

    use super::{parts_report, stock_key};

    fn room() -> Room {
        Room::new(4000.0, 3000.0, 2500.0).unwrap()
    }

    fn panel(length: f64, width: f64) -> Panel {
        let mut panel = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
        panel.length = length;
        panel.width = width;
        panel
    }

    #[test]
    fn identical_unnamed_panels_collapse_into_one_row_with_a_count() {
        let mut project = Project::new("Test", room());
        project.panels = vec![
            panel(600.0, 400.0),
            panel(600.0, 400.0),
            panel(600.0, 400.0),
        ];
        let report = parts_report(&project, "");
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].rows.len(), 1);
        assert_eq!(report.groups[0].rows[0].count, 3);
        assert_eq!(report.groups[0].rows[0].name, "Panel 1");
        assert_eq!(report.groups[0].rows[0].indices, vec![0, 1, 2]);
    }

    #[test]
    fn different_typed_names_stay_separate_rows() {
        let mut project = Project::new("Test", room());
        let mut shelf = panel(600.0, 400.0);
        shelf.name = Some("Shelf".into());
        let mut back = panel(600.0, 400.0);
        back.name = Some("Back".into());
        project.panels = vec![shelf, back];
        let report = parts_report(&project, "");
        assert_eq!(report.groups[0].rows.len(), 2);
    }

    #[test]
    fn a_stock_label_names_the_colour_once() {
        let key = stock_key(&panel(600.0, 400.0));
        assert_eq!(key.label(), "Chipboard · 16 mm · #d2b48c");
    }

    #[test]
    fn stock_keys_differ_by_colour_decor_and_thickness() {
        let mut a = panel(600.0, 400.0);
        let mut b = a.clone();
        b.color = [1, 2, 3];
        assert_ne!(stock_key(&a), stock_key(&b));
        b = a.clone();
        b.decor = crate::decor::WOOD;
        assert_ne!(stock_key(&a), stock_key(&b));
        b = a.clone();
        b.thickness = 18.0;
        assert_ne!(stock_key(&a), stock_key(&b));
        a.thickness = 16.04;
        b = a.clone();
        b.thickness = 16.0;
        assert_eq!(stock_key(&a), stock_key(&b), "thickness groups to 0.1 mm");
    }

    #[test]
    fn areas_are_square_metres_of_visible_parts() {
        let mut project = Project::new("Test", room());
        project.panels = vec![panel(1000.0, 500.0), panel(1000.0, 500.0)];
        let report = parts_report(&project, "");
        assert_eq!(report.panel_count, 2);
        assert!((report.area_m2 - 1.0).abs() < 1e-9);
        assert!((report.groups[0].rows[0].area_m2 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_filter_matches_the_visible_name_case_insensitively() {
        let mut project = Project::new("Test", room());
        let mut shelf = panel(600.0, 400.0);
        shelf.name = Some("Полка".into());
        project.panels = vec![shelf, panel(700.0, 300.0)];
        assert_eq!(parts_report(&project, "полк").panel_count, 1);
        assert_eq!(parts_report(&project, "").panel_count, 2);
        assert_eq!(parts_report(&project, "нет").panel_count, 0);
    }

    #[test]
    fn an_empty_filter_keeps_every_part_and_an_empty_project_reports_nothing() {
        let empty = Project::new("Test", room());
        let report = parts_report(&empty, "");
        assert!(report.groups.is_empty());
        assert_eq!(report.panel_count, 0);
        assert_eq!(report.area_m2, 0.0);
    }

    #[test]
    fn the_report_order_is_deterministic() {
        let mut project = Project::new("Test", room());
        project.panels = vec![
            panel(300.0, 200.0),
            panel(900.0, 100.0),
            panel(300.0, 200.0),
        ];
        let a = parts_report(&project, "");
        let b = parts_report(&project, "");
        assert_eq!(a.groups.len(), b.groups.len());
        for (x, y) in a.groups.iter().zip(b.groups.iter()) {
            assert_eq!(x.key, y.key);
            assert_eq!(x.rows.len(), y.rows.len());
        }
        // The bigger part comes first, even though the two smaller ones add up
        // to more area together.
        assert_eq!(a.groups[0].rows[0].length, 900.0);
    }
}
