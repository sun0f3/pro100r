//! The editor-side file workflow: Save, Save As, reopen and error reporting.
//!
//! These are state-level tests: they drive `RootView`'s file actions directly,
//! without painting, because the dialogs themselves are covered by the UI
//! acceptance tests.

use pro100r_core::document::{Project, Room};
use pro100r_core::geometry::Vec3;
use pro100r_core::io::storage;
use pro100r_core::scene::pick::ActiveSurface;
use pro100r_engine::Engine;
use pro100r_ui::app::shell::RootView;

fn new_root(name: &str) -> RootView {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    RootView::new(Engine::new(Project::new(name, room)))
}

/// The full editor-side file workflow: Save into the storage directory, Save As
/// under a new name, reopen, and report failures. One test keeps the
/// `PRO100R_DATA_DIR` override race-free.
#[test]
fn save_save_as_and_open_round_trip_through_the_editor() {
    let dir = std::env::temp_dir().join("pro100r-egui-app-files");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut root = new_root("Кухня");
    let index = root
        .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
        .expect("the panel must be placed");
    let panel = root.state.engine.panel(index).unwrap().clone();

    root.save().expect("the first save must succeed");
    let first_path = storage::project_path("Кухня");
    assert!(first_path.exists(), "Save must write the project file");
    assert_eq!(root.path(), Some(first_path.as_path()));
    assert!(
        root.state
            .status_message
            .as_deref()
            .is_some_and(|message| message.contains("сохранён")),
        "the status bar must confirm the save"
    );

    root.save_as("Гостиная").expect("Save As must succeed");
    let second_path = storage::project_path("Гостиная");
    assert!(second_path.exists(), "Save As must write a new file");
    assert_eq!(
        root.state.engine.project().name,
        "Гостиная",
        "Save As renames the project"
    );
    assert_eq!(root.path(), Some(second_path.as_path()));

    // Reopening starts from an empty history and restores the panel.
    let mut reopened = new_root("Temp");
    reopened
        .open_path(&second_path)
        .expect("the saved project must reopen");
    assert_eq!(reopened.state.engine.project().name, "Гостиная");
    assert_eq!(reopened.state.engine.panels().len(), 1);
    assert_eq!(reopened.state.engine.panels()[0], panel);
    assert!(
        !reopened.state.engine.can_undo(),
        "the undo history must not survive a reopen"
    );

    // A blank name is rejected without writing.
    assert!(reopened.save_as("   ").is_err());
    assert_eq!(reopened.state.engine.project().name, "Гостиная");

    // An unreadable file is reported, not a crash.
    assert!(reopened.open_path(&dir.join("missing.json")).is_err());
    assert!(reopened.state.status_message.is_some());

    // A save that cannot create the storage directory is reported in the
    // status bar and leaves the editor usable.
    let mut failing = new_root("Fail");
    std::env::set_var("PRO100R_DATA_DIR", "/dev/null/pro100r-cannot-exist");
    assert!(failing.save().is_err(), "the save must fail");
    assert!(failing.state.status_message.is_some());
    assert!(failing.state.engine.project().name == "Fail");

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}
