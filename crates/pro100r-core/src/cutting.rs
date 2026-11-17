//! The cutting plan: parts laid out on sheets of stock, with the share of the
//! sheet area they use.
//!
//! Headless by design. The nesting is a deterministic guillotine best-fit:
//! parts are placed in the free rectangle that leaves the least waste, and each
//! free rectangle is cut into a right and a bottom remainder with the saw kerf
//! between them. Determinism matters more than optimality here: the same
//! project must always produce the same plan, and the percentage must be
//! honest about what the plan really uses.
//!
//! The algorithm sits behind [`plan`], so a smarter optimiser can replace the
//! body without touching the screen that draws it.

use std::collections::BTreeMap;

use crate::document::{Material, Panel, Project};
use crate::report::{stock_key, StockKey};

/// The stock a project is cut from: the sheet size, the saw kerf and the waste
/// edge. Thickness is not here — it belongs to the stock group, so one format
/// serves every thickness.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SheetFormat {
    pub length: f64,
    pub width: f64,
    /// The width of the saw cut between two parts.
    pub kerf: f64,
    /// The unusable edge on every side of the sheet.
    pub trim: f64,
}

impl Default for SheetFormat {
    fn default() -> Self {
        Self {
            length: 2800.0,
            width: 2070.0,
            kerf: 4.0,
            trim: 10.0,
        }
    }
}

impl SheetFormat {
    /// The area a part may occupy, or `None` when the format cannot be used at
    /// all (a zero side, trim wider than the sheet, a NaN typed into a field).
    pub fn usable(&self) -> Option<(f64, f64)> {
        let finite = [self.length, self.width, self.kerf, self.trim]
            .iter()
            .all(|value| value.is_finite());
        if !finite || self.kerf < 0.0 {
            return None;
        }
        let length = self.length - 2.0 * self.trim;
        let width = self.width - 2.0 * self.trim;
        if length > 0.0 && width > 0.0 {
            Some((length, width))
        } else {
            None
        }
    }

    fn area_m2(&self) -> f64 {
        self.length * self.width / 1e6
    }
}

/// One part on one sheet. `x` grows rightwards and `y` downwards from the
/// usable area's top-left corner, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// The panel's index in the project.
    pub part: usize,
    pub x: f64,
    pub y: f64,
    pub length: f64,
    pub width: f64,
    pub rotated: bool,
}

impl Placement {
    fn area_m2(&self) -> f64 {
        self.length * self.width / 1e6
    }
}

/// One sheet's worth of parts.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetPlan {
    pub stock: StockKey,
    pub placements: Vec<Placement>,
    pub used_m2: f64,
}

/// The whole plan.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CuttingPlan {
    pub format: SheetFormat,
    pub sheets: Vec<SheetPlan>,
    /// Panels that fit on no sheet, in document order.
    pub unplaced: Vec<usize>,
    pub used_m2: f64,
    /// The full area of every sheet, trim included.
    pub sheets_m2: f64,
    /// `used_m2 / sheets_m2`, or `0.0` without sheets.
    pub utilization: f64,
}

/// Lays the project's panels out on sheets of `format`.
pub fn plan(project: &Project, format: &SheetFormat) -> CuttingPlan {
    let Some((usable_l, usable_w)) = format.usable() else {
        return CuttingPlan {
            format: *format,
            sheets: Vec::new(),
            unplaced: (0..project.panels.len()).collect(),
            used_m2: 0.0,
            sheets_m2: 0.0,
            utilization: 0.0,
        };
    };

    let mut groups: BTreeMap<StockKey, Vec<usize>> = BTreeMap::new();
    for (index, panel) in project.panels.iter().enumerate() {
        groups.entry(stock_key(panel)).or_default().push(index);
    }

    let mut plan = CuttingPlan {
        format: *format,
        ..CuttingPlan::default()
    };
    for (stock, mut parts) in groups {
        parts.sort_by(|a, b| {
            let pa = &project.panels[*a];
            let pb = &project.panels[*b];
            let long_a = pa.length.max(pa.width);
            let long_b = pb.length.max(pb.width);
            long_b
                .partial_cmp(&long_a)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    let area_a = pa.length * pa.width;
                    let area_b = pb.length * pb.width;
                    area_b
                        .partial_cmp(&area_a)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.cmp(b))
        });

        let mut open: Vec<FreeRect> = Vec::new();
        for index in parts {
            let panel = &project.panels[index];
            let rotated_allowed = panel.decor == crate::decor::FLAT;
            let best = best_fit(&open, panel);
            let (slot, rotated) = match best {
                Some(fit) => fit,
                None => {
                    if !fits_any(panel, usable_l, usable_w, rotated_allowed) {
                        plan.unplaced.push(index);
                        continue;
                    }
                    open.push(FreeRect {
                        x: 0.0,
                        y: 0.0,
                        length: usable_l,
                        width: usable_w,
                        sheet: plan.sheets.len(),
                    });
                    plan.sheets.push(SheetPlan {
                        stock,
                        placements: Vec::new(),
                        used_m2: 0.0,
                    });
                    match best_fit(&open, panel) {
                        Some(fit) => fit,
                        None => {
                            plan.unplaced.push(index);
                            continue;
                        }
                    }
                }
            };

            let rect = open.remove(slot);
            let (length, width) = if rotated {
                (panel.width, panel.length)
            } else {
                (panel.length, panel.width)
            };
            plan.sheets[rect.sheet].placements.push(Placement {
                part: index,
                x: rect.x,
                y: rect.y,
                length,
                width,
                rotated,
            });
            split(&mut open, rect, length, width, format.kerf);
        }
    }

    let mut used_m2 = 0.0;
    for sheet in &mut plan.sheets {
        sheet.used_m2 = sheet
            .placements
            .iter()
            .map(|placement| placement.area_m2())
            .sum();
        used_m2 += sheet.used_m2;
    }
    plan.used_m2 = used_m2;
    plan.sheets_m2 = plan.sheets.len() as f64 * format.area_m2();
    plan.utilization = if plan.sheets_m2 > 0.0 {
        plan.used_m2 / plan.sheets_m2
    } else {
        0.0
    };
    plan.unplaced.sort_unstable();
    plan
}

/// A stable fingerprint of everything the plan depends on: the format and the
/// panels' sizes, stock and names. Moving a panel does not change it.
pub fn plan_signature(project: &Project, format: &SheetFormat) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for value in [format.length, format.width, format.kerf, format.trim] {
        mix(&mut hash, &value.to_bits().to_le_bytes());
    }
    for panel in &project.panels {
        for value in [panel.length, panel.width, panel.thickness] {
            mix(&mut hash, &value.to_bits().to_le_bytes());
        }
        let material = match panel.material {
            Material::Chipboard => 0u8,
            Material::Mdf => 1u8,
        };
        mix(&mut hash, &[material]);
        mix(&mut hash, &panel.color);
        mix(&mut hash, &[panel.decor]);
        match &panel.name {
            Some(name) => {
                mix(&mut hash, &[1]);
                mix(&mut hash, name.as_bytes());
            }
            None => mix(&mut hash, &[0]),
        }
    }
    hash
}

fn mix(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100_0000_01b3);
    }
}

/// A free rectangle on a sheet, in usable-area coordinates.
#[derive(Clone, Copy, Debug)]
struct FreeRect {
    x: f64,
    y: f64,
    length: f64,
    width: f64,
    sheet: usize,
}

/// The free rectangle and orientation that would leave the least waste:
/// returns `(rect index, rotated)`.
fn best_fit(open: &[FreeRect], panel: &Panel) -> Option<(usize, bool)> {
    let rotated_allowed = panel.decor == crate::decor::FLAT;
    let mut best: Option<(usize, bool, f64)> = None;
    for (slot, rect) in open.iter().enumerate() {
        for (rotated, (length, width)) in [
            (false, (panel.length, panel.width)),
            (true, (panel.width, panel.length)),
        ] {
            if rotated && !rotated_allowed {
                continue;
            }
            if length > rect.length + 1e-9 || width > rect.width + 1e-9 {
                continue;
            }
            let leftover = rect.length * rect.width - length * width;
            let candidate = (slot, rotated, leftover);
            let better = match best {
                None => true,
                Some((best_slot, best_rotated, best_leftover)) => {
                    let same = (leftover - best_leftover).abs() < 1e-9;
                    if same {
                        // Prefer the rect higher up and further left, and the
                        // unrotated orientation.
                        let here = &open[slot];
                        let there = &open[best_slot];
                        (here.y, here.x) < (there.y, there.x)
                            || ((here.y, here.x) == (there.y, there.x) && !rotated && best_rotated)
                    } else {
                        leftover < best_leftover
                    }
                }
            };
            if better {
                best = Some(candidate);
            }
        }
    }
    best.map(|(slot, rotated, _)| (slot, rotated))
}

fn fits_any(panel: &Panel, usable_l: f64, usable_w: f64, rotated_allowed: bool) -> bool {
    let straight = panel.length <= usable_l + 1e-9 && panel.width <= usable_w + 1e-9;
    let turned =
        rotated_allowed && panel.width <= usable_l + 1e-9 && panel.length <= usable_w + 1e-9;
    straight || turned
}

/// Replaces a used rectangle with its right and bottom remainders, keeping the
/// kerf between them and the part.
fn split(open: &mut Vec<FreeRect>, rect: FreeRect, length: f64, width: f64, kerf: f64) {
    let right = FreeRect {
        x: rect.x + length + kerf,
        y: rect.y,
        length: rect.length - length - kerf,
        width,
        sheet: rect.sheet,
    };
    let bottom = FreeRect {
        x: rect.x,
        y: rect.y + width + kerf,
        length: rect.length,
        width: rect.width - width - kerf,
        sheet: rect.sheet,
    };
    for remainder in [right, bottom] {
        if remainder.length >= kerf && remainder.width >= kerf {
            open.push(remainder);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::document::{Orientation, Panel, Project, Room};
    use crate::geometry::Vec3;

    use super::{plan, plan_signature, SheetFormat};

    fn room() -> Room {
        Room::new(4000.0, 3000.0, 2500.0).unwrap()
    }

    fn panel(length: f64, width: f64) -> Panel {
        let mut panel = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
        panel.length = length;
        panel.width = width;
        panel
    }

    fn sheet() -> SheetFormat {
        SheetFormat {
            length: 1000.0,
            width: 600.0,
            kerf: 4.0,
            trim: 10.0,
        }
    }

    #[test]
    fn every_part_lands_inside_the_usable_sheet_and_keeps_the_kerf() {
        let mut project = Project::new("Test", room());
        project.panels = vec![
            panel(400.0, 300.0),
            panel(400.0, 300.0),
            panel(300.0, 200.0),
        ];
        let plan = plan(&project, &sheet());
        assert!(!plan.sheets.is_empty());
        let (usable_l, usable_w) = sheet().usable().unwrap();
        let mut rects = Vec::new();
        for (sheet_index, s) in plan.sheets.iter().enumerate() {
            for p in &s.placements {
                assert!(p.x >= 0.0 && p.y >= 0.0);
                assert!(p.x + p.length <= usable_l + 1e-9, "{p:?}");
                assert!(p.y + p.width <= usable_w + 1e-9, "{p:?}");
                rects.push((sheet_index, p.x, p.y, p.length, p.width));
            }
        }
        // No two parts closer than the kerf, on the same sheet.
        for i in 0..rects.len() {
            for j in i + 1..rects.len() {
                if rects[i].0 != rects[j].0 {
                    continue;
                }
                let (_, ax, ay, al, aw) = rects[i];
                let (_, bx, by, bl, bw) = rects[j];
                let apart = ax + al + sheet().kerf <= bx + 1e-9
                    || bx + bl + sheet().kerf <= ax + 1e-9
                    || ay + aw + sheet().kerf <= by + 1e-9
                    || by + bw + sheet().kerf <= ay + 1e-9;
                assert!(apart, "parts overlap or touch inside the kerf");
            }
        }
    }

    #[test]
    fn a_part_exactly_the_usable_size_fits_and_fills_the_usable_area() {
        let mut project = Project::new("Test", room());
        let (l, w) = sheet().usable().unwrap();
        project.panels = vec![panel(l, w)];
        let plan = plan(&project, &sheet());
        assert_eq!(plan.sheets.len(), 1);
        assert_eq!(plan.sheets[0].placements.len(), 1);
        assert!(plan.unplaced.is_empty());
        // The percentage counts the whole sheet, so the trim shows up as waste.
        let expected = (l * w) / (sheet().length * sheet().width);
        assert!((plan.utilization - expected).abs() < 1e-9);
    }

    #[test]
    fn wood_grain_parts_are_never_rotated() {
        // Usable is 980 × 580; 560 × 960 only fits turned by 90 degrees.
        let mut project = Project::new("Test", room());
        let mut grain = panel(560.0, 960.0);
        grain.decor = crate::decor::WOOD;
        project.panels = vec![grain];
        let refused = plan(&project, &sheet());
        assert!(refused.sheets.is_empty(), "a grain part must not be turned");
        assert_eq!(refused.unplaced, vec![0]);

        let mut flat = panel(560.0, 960.0);
        flat.decor = crate::decor::FLAT;
        project.panels = vec![flat];
        let plan = plan(&project, &sheet());
        assert!(plan.sheets[0].placements[0].rotated);
        assert!(plan.unplaced.is_empty());
    }

    #[test]
    fn a_part_too_big_for_the_sheet_is_reported_unplaced() {
        let mut project = Project::new("Test", room());
        project.panels = vec![panel(2000.0, 2000.0)];
        let plan = plan(&project, &sheet());
        assert!(plan.sheets.is_empty());
        assert_eq!(plan.unplaced, vec![0]);
    }

    #[test]
    fn an_unusable_format_places_nothing_instead_of_dividing_by_zero() {
        for bad in [
            SheetFormat {
                length: 0.0,
                width: 600.0,
                kerf: 4.0,
                trim: 10.0,
            },
            SheetFormat {
                length: 1000.0,
                width: 600.0,
                kerf: 4.0,
                trim: 400.0,
            },
            SheetFormat {
                length: 1000.0,
                width: 600.0,
                kerf: f64::NAN,
                trim: 10.0,
            },
        ] {
            let mut project = Project::new("Test", room());
            project.panels = vec![panel(100.0, 100.0)];
            let plan = plan(&project, &bad);
            assert!(plan.sheets.is_empty());
            assert_eq!(plan.unplaced, vec![0]);
            assert_eq!(plan.utilization, 0.0);
            assert!(plan.utilization.is_finite());
        }
    }

    #[test]
    fn utilisation_is_used_area_over_sheet_area() {
        let mut project = Project::new("Test", room());
        project.panels = vec![panel(200.0, 100.0)];
        let plan = plan(&project, &sheet());
        let sheet_area = sheet().length * sheet().width / 1e6;
        assert!((plan.sheets_m2 - sheet_area).abs() < 1e-9);
        assert!((plan.utilization - 0.02 / sheet_area).abs() < 1e-9);
    }

    #[test]
    fn the_plan_and_its_signature_are_deterministic() {
        let mut project = Project::new("Test", room());
        project.panels = vec![
            panel(400.0, 300.0),
            panel(300.0, 200.0),
            panel(400.0, 300.0),
        ];
        let a = plan(&project, &sheet());
        let b = plan(&project, &sheet());
        assert_eq!(a.sheets.len(), b.sheets.len());
        for (x, y) in a.sheets.iter().zip(b.sheets.iter()) {
            assert_eq!(x.placements, y.placements);
        }
        let first = plan_signature(&project, &sheet());
        assert_eq!(first, plan_signature(&project, &sheet()));
        project.panels[0].length = 401.0;
        assert_ne!(first, plan_signature(&project, &sheet()));
        project.panels[0].length = 400.0;
        project.panels[0].position.x += 10.0;
        assert_eq!(
            first,
            plan_signature(&project, &sheet()),
            "moving a panel changes nothing"
        );
        project.panels[0].name = Some("Shelf".into());
        assert_ne!(
            first,
            plan_signature(&project, &sheet()),
            "the plan carries names"
        );
    }
}
