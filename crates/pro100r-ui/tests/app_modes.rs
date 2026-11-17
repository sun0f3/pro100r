//! The workbench's modes and the parts list, driven headlessly through egui.
//!
//! A mode is a full-screen composition over one shared document: switching
//! replaces the ribbon, the centre and the status bar, and keeps the project,
//! its history and the selection. These tests address the mode switcher, the
//! List screen and the command gate by the names they publish.

mod support;

use egui::{Key, Modifiers};
use pro100r_core::document::{Orientation, Panel, Project, Room};
use pro100r_core::geometry::Vec3;
use pro100r_engine::Engine;
use pro100r_ui::app::shell::RootView;
use pro100r_ui::app::Mode;
use support::EditorHarness;

fn harness(names: &[Option<&str>]) -> EditorHarness {
    let mut engine = Engine::new(Project::new(
        "Test",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ));
    for name in names {
        let mut panel = Panel::new(Vec3::new(1000.0, 1000.0, 0.0), Orientation::LengthAlongX);
        panel.name = name.map(str::to_owned);
        engine.add_panel(panel);
    }
    EditorHarness::new(RootView::new(engine))
}

#[test]
fn the_switcher_block_is_on_the_ribbon_and_opens_a_dropdown() {
    let mut h = harness(&[None]);
    assert!(h.has("mode-switcher"));
    h.click("mode-switcher");
    for id in [
        "mode-option-design",
        "mode-option-list",
        "mode-option-cutting",
    ] {
        assert!(h.has(id), "the dropdown must list {id}");
    }
}

#[test]
fn choosing_list_replaces_the_workbench_and_keeps_the_selection() {
    let mut h = harness(&[None, None]);
    h.app.state.select_only(1);
    h.click("mode-switcher");
    h.click("mode-option-list");
    assert_eq!(h.app.state.mode, Mode::List);
    assert!(h.has("parts-list"));
    assert!(!h.has("ribbon-tab-Model"), "Design's tabs belong to Design");
    assert!(!h.has("viewport"), "List paints no 3D");
    assert!(!h.has("feature-manager"));
    assert_eq!(h.app.state.selected, Some(1), "the selection survives");
}

#[test]
fn the_switcher_is_locked_while_a_dialog_is_open() {
    let mut h = harness(&[None]);
    h.app.state.select_only(0);
    h.app.open_settings();
    h.frame();
    h.click("mode-switcher");
    assert!(!h.has("mode-option-list"), "the dropdown stays shut");
    assert_eq!(h.app.state.mode, Mode::Design);
}

#[test]
fn the_switcher_is_locked_during_a_drag() {
    // List has no viewport, so nothing normalises the gesture between frames
    // and the live drag the switcher must respect actually stays live.
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.app.interaction = pro100r_ui::app::viewport::Gesture::Orbit;
    h.click("mode-switcher");
    assert!(
        !h.has("mode-option-list"),
        "a live gesture keeps the switcher shut"
    );
    assert_eq!(h.app.state.mode, Mode::List);
}

#[test]
fn cutting_is_listed_as_planned_until_its_screen_exists() {
    let mut h = harness(&[None]);
    h.click("mode-switcher");
    assert!(h.has("mode-option-cutting"), "the mode is named");
    h.click("mode-option-cutting");
    assert_eq!(h.app.state.mode, Mode::Design, "and cannot be picked yet");
}

#[test]
fn list_rows_report_counts_and_the_status_bar_totals_them() {
    let mut h = harness(&[None, None, None]);
    h.app.set_mode(Mode::List);
    h.frame();
    assert!(h.has("parts-row-0"));
    assert!(!h.has("parts-row-1"), "three identical panels are one row");
    let text = h.app.status_text();
    assert!(text.contains("3 parts"), "{text}");
    assert!(text.contains("m²"), "{text}");
}

#[test]
fn the_filter_hides_rows_and_says_how_many_are_shown() {
    let mut h = harness(&[Some("Shelf"), None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.type_into("parts-filter", "SHEL");
    assert!(h.has("parts-row-0"));
    assert!(!h.has("parts-row-1"));
    let panels = h.app.state.engine.panels().len();
    h.key(Key::Delete, Modifiers::NONE);
    h.frame();
    assert_eq!(
        h.app.state.engine.panels().len(),
        panels,
        "Delete edits the filter, not the project"
    );
    h.replace_text("parts-filter", "полка");
    assert!(!h.has("parts-row-0"), "no row matches a Cyrillic needle");
    assert!(
        h.has("parts-list"),
        "the screen stays, with its empty state"
    );
}

#[test]
fn a_list_row_selects_every_panel_behind_it() {
    let mut h = harness(&[None, None, None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.click("parts-row-0");
    assert_eq!(h.app.state.selection_count(), 3);
}

#[test]
fn editing_commands_are_disabled_outside_design() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::List);
    assert!(!pro100r_ui::app::commands::enabled(
        pro100r_ui::app::commands::CommandId::EditDelete,
        &h.app.state
    ));
    assert!(!pro100r_ui::app::commands::enabled(
        pro100r_ui::app::commands::CommandId::EditUndo,
        &h.app.state
    ));
}

#[test]
fn deleting_while_in_list_is_refused() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.app.delete_selected();
    assert_eq!(h.app.state.engine.panels().len(), 1, "nothing was deleted");
}

#[test]
fn the_status_bar_shows_the_parts_total_in_list() {
    let mut h = harness(&[None, None]);
    h.app.set_mode(Mode::List);
    h.frame();
    let texts: Vec<String> = pro100r_ui::app::status_bar::segments(&h.app.state)
        .into_iter()
        .map(|(text, _)| text)
        .collect();
    assert!(
        texts.iter().any(|text| text.contains("2 parts")),
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.contains("Conflicts")),
        "the Design readout does not belong on the List screen: {texts:?}"
    );
}
