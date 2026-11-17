//! The workbench's modes and the parts list, driven headlessly through egui.
//!
//! A mode is a full-screen composition over one shared document: switching
//! replaces the ribbon, the centre and the status bar, and keeps the project,
//! its history and the selection. These tests address the mode switcher, the
//! List screen and the command gate by the names they publish.

mod support;

use egui::{Key, Modifiers};
use pro100r_core::cutting::SheetFormat;
use pro100r_core::document::{Orientation, Panel, Project, Room};
use pro100r_core::geometry::Vec3;
use pro100r_engine::Engine;
use pro100r_ui::app::shell::{Chrome, RootView};
use pro100r_ui::app::Mode;
use support::{EditorHarness, SCREEN};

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
fn choosing_cutting_opens_the_cutting_screen() {
    let mut h = harness(&[None]);
    h.click("mode-switcher");
    assert!(h.has("mode-option-cutting"), "the mode is named");
    h.click("mode-option-cutting");
    assert_eq!(h.app.state.mode, Mode::Cutting);
    assert!(h.has("cutting-plan"));
    assert!(!h.has("ribbon-tab-Model"), "Design's tabs stay in Design");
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

#[test]
fn cutting_shows_the_sheets_and_the_utilization() {
    let mut h = harness(&[None, None, None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    assert!(h.has("cutting-plan"));
    assert!(h.has("cutting-sheet-0"));
    let text = h.app.status_text();
    assert!(text.contains('%'), "{text}");
    assert!(h.has("cutting-format-length"));
}

#[test]
fn the_plan_is_cached_and_recomputed_when_the_document_changes() {
    let mut h = harness(&[None, None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    assert_eq!(h.app.cutting_plan().unwrap().sheets[0].placements.len(), 2);
    // The document changes behind the screen (an undo is refused there, which
    // another test pins); the cache must still follow it.
    h.app.state.engine.undo();
    h.frame();
    assert_eq!(h.app.state.engine.panels().len(), 1);
    assert_eq!(
        h.app.cutting_plan().unwrap().sheets[0].placements.len(),
        1,
        "the cached plan followed the document"
    );
}

#[test]
fn typing_a_smaller_sheet_format_increases_the_number_of_sheets() {
    let mut h = harness(&[None; 6]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    let before = h.app.cutting_plan().unwrap().sheets.len();
    h.replace_text("cutting-format-length", "900");
    h.replace_text("cutting-format-width", "700");
    h.frame();
    assert_eq!(h.app.state.engine.project().sheet.length, 900.0);
    assert!(h.app.cutting_plan().unwrap().sheets.len() > before);
}

#[test]
fn an_unusable_format_reports_parts_unplaced_without_a_percentage() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    h.replace_text("cutting-format-width", "10");
    h.frame();
    let plan = h.app.cutting_plan().unwrap();
    assert!(plan.sheets.is_empty());
    assert_eq!(plan.unplaced.len(), 1);
    assert!(plan.utilization.is_finite());
    assert!(h.has("cutting-unplaced"));
}

#[test]
fn a_click_on_a_cut_part_selects_its_panel() {
    let mut h = harness(&[None, None, None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    h.click("cutting-part-0");
    assert_eq!(h.app.state.selection_count(), 1);
}

#[test]
fn opening_a_project_in_cutting_keeps_that_project_s_sheet_format() {
    let dir = std::env::temp_dir().join("pro100r-modes-open");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut saved = harness(&[None]);
    saved.app.state.engine.set_sheet_format(SheetFormat {
        length: 2000.0,
        width: 1000.0,
        kerf: 3.0,
        trim: 5.0,
    });
    saved.app.save().expect("the project must save");
    let path = saved.app.path().expect("a saved path").to_path_buf();

    // Another project, with Cutting open and its strip primed from a format
    // the user then edits.
    let mut other = harness(&[None]);
    other.app.set_mode(Mode::Cutting);
    other.frame();
    other.replace_text("cutting-format-length", "1500");
    other.frame();
    other.app.open_path(&path).expect("the file must open");
    other.frame();
    assert_eq!(
        other.app.state.engine.project().sheet.length,
        2000.0,
        "the opened file's own format wins over the strip's leftover draft"
    );
    assert_eq!(other.app.state.engine.project().sheet.width, 1000.0);
}

#[test]
fn the_unplaced_card_sits_inside_the_screen() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    h.replace_text("cutting-format-width", "10");
    h.frame();
    let card = h.rect("cutting-unplaced");
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, SCREEN);
    let chrome = Chrome::layout(screen, &h.app.state);
    assert!(
        chrome.content.contains_rect(card),
        "the card {card:?} must sit inside the content {:?}",
        chrome.content
    );
}

#[test]
fn f11_in_list_shows_the_list_full_screen() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.key(Key::F11, Modifiers::NONE);
    h.frame();
    assert!(h.app.state.fullscreen, "F11 must work outside Design");
    assert!(h.has("parts-list"), "the list is still painted");
    assert!(!h.has("app-bar"), "the chrome is gone");
    h.key(Key::F11, Modifiers::NONE);
    h.frame();
    assert!(!h.app.state.fullscreen);
    assert!(h.has("app-bar"), "and comes back");
}

#[test]
fn typing_a_zero_width_is_taken_and_places_nothing() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::Cutting);
    h.frame();
    h.replace_text("cutting-format-width", "0");
    h.frame();
    assert_eq!(
        h.app.state.engine.project().sheet.width,
        0.0,
        "the field must not silently keep an older value"
    );
    let plan = h.app.cutting_plan().expect("a plan");
    assert!(plan.sheets.is_empty());
    assert_eq!(plan.unplaced.len(), 1);
}

#[test]
fn a_filter_that_hides_everything_says_so_in_the_status_bar() {
    let mut h = harness(&[None, None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.type_into("parts-filter", "zzz");
    h.frame();
    let text = h.app.status_text();
    assert!(!text.contains("No panels yet"), "{text}");
    assert!(text.contains("0 of 2"), "{text}");
}

#[test]
fn file_shortcuts_still_work_in_list() {
    let mut h = harness(&[None]);
    h.app.set_mode(Mode::List);
    h.frame();
    h.key(Key::N, Modifiers::COMMAND);
    h.frame();
    assert!(
        h.app.state.new_project_requested,
        "Cmd+N must not be a keyboard dead end outside Design"
    );
}
