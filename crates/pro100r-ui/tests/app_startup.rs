//! The startup screen's acceptance tests, driven headlessly through egui.
//!
//! The screen is the application's landing page: it creates a project from a
//! name and a room, opens a saved project, and hands the window to the editor.
//! File > New in the editor hands it back. One test keeps the
//! `PRO100R_DATA_DIR` override race-free.

mod support;

use pro100r_core::document::{CollisionMode, Project, Room, View};
use pro100r_core::io::storage;
use pro100r_ui::app::startup::{StartupScreen, StartupView};
use support::StartupHarness;

/// The screen currently showing.
fn screen(harness: &StartupHarness) -> StartupScreen {
    harness.app.screen()
}

#[test]
fn the_startup_screen_chooses_between_creating_and_opening() {
    let dir = std::env::temp_dir().join("pro100r-egui-startup-test");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut h = StartupHarness::new(StartupView::new());
    assert_eq!(screen(&h), StartupScreen::Choice);

    h.click("startup-create");
    assert_eq!(screen(&h), StartupScreen::Create);

    h.click("create-back");
    assert_eq!(screen(&h), StartupScreen::Choice);

    h.click("startup-open");
    assert_eq!(screen(&h), StartupScreen::Open);

    h.click("open-back");
    assert_eq!(screen(&h), StartupScreen::Choice);

    // The new-project form creates a project and hands the window to the
    // editor.
    h.click("startup-create");
    h.replace_text("project-name", "Тест");
    h.replace_text("room-width", "5000");
    h.click("new-project");
    assert!(
        h.app.editor().is_some(),
        "creating a project must open the editor"
    );
    let editor = h.app.editor().unwrap();
    assert_eq!(editor.state.engine.project().name, "Тест");
    assert_eq!(editor.state.engine.project().room.width, 5000.0);

    // File > New returns to the startup screen's new-project form.
    h.click("menubar-File");
    assert!(h.has("menu-file.new"), "the File menu must open");
    h.click("menu-file.new");
    assert!(h.app.editor().is_none(), "File > New must close the editor");
    assert_eq!(screen(&h), StartupScreen::Create);

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_open_dialog_lists_and_opens_a_saved_project() {
    let dir = std::env::temp_dir().join("pro100r-egui-startup-open");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let room = Room::new(3000.0, 2000.0, 2500.0).unwrap();
    let saved = Project::new("Сохранённый", room);
    storage::save(&saved, View::Top, CollisionMode::Advanced).unwrap();

    let mut h = StartupHarness::new(StartupView::new());
    h.click("startup-open");
    assert_eq!(screen(&h), StartupScreen::Open);
    assert!(h.has("open-project-0"), "the saved project must be listed");
    h.click("open-project-0");

    let editor = h.app.editor().expect("clicking a saved project opens it");
    assert_eq!(editor.state.engine.project().name, "Сохранённый");
    assert_eq!(
        editor.state.engine.view(),
        View::Top,
        "the saved session view must be restored"
    );

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_rejected_room_size_keeps_the_form_open_with_an_error() {
    let mut h = StartupHarness::new(StartupView::new());
    h.click("startup-create");
    h.replace_text("room-width", "0");
    h.click("new-project");
    assert!(
        h.app.editor().is_none(),
        "an invalid room must not create a project"
    );
    assert_eq!(screen(&h), StartupScreen::Create);
    assert_eq!(
        h.app.screen(),
        StartupScreen::Create,
        "the form stays open so the value can be corrected"
    );
}
