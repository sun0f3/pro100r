//! The appearance acceptance test: choosing a theme applies at once and
//! survives a restart.
//!
//! A separate test binary runs alone with its own `PRO100R_DATA_DIR`, so the
//! settings file it writes belongs to a throw-away directory.

mod support;

use pro100r_core::document::{Project, Room};
use pro100r_core::io::appearance;
use pro100r_core::theme::{Theme, Tokens};
use pro100r_engine::Engine;
use pro100r_ui::app::shell::RootView;
use support::EditorHarness;

fn engine() -> Engine {
    Engine::new(Project::new(
        "Theme",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ))
}

#[test]
fn choosing_a_theme_applies_it_and_survives_a_restart() {
    let dir = std::env::temp_dir().join("pro100r-egui-theme");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut h = EditorHarness::new(RootView::new(engine()));
    h.click("menubar-View");
    h.click("menu-view.theme.light");

    assert_eq!(Theme::current(), Theme::Light, "the theme must switch");
    assert_eq!(Tokens::get(), Tokens::LIGHT, "the palette must follow");
    assert!(
        appearance::path().starts_with(&dir),
        "the settings file must stay in the test data directory"
    );
    assert_eq!(
        appearance::load().theme,
        Theme::Light,
        "the choice must be written to settings.json"
    );

    // A fresh launch reads the saved theme back.
    let _fresh = pro100r_ui::app::StartupView::with_theme(appearance::load().theme);
    assert_eq!(Theme::current(), Theme::Light);
    assert_eq!(Tokens::get(), Tokens::LIGHT);

    // Switching back persists as well.
    h.click("menubar-View");
    h.click("menu-view.theme.dark");
    assert_eq!(Theme::current(), Theme::Dark);
    assert_eq!(Tokens::get(), Tokens::DARK);
    assert_eq!(appearance::load().theme, Theme::Dark);

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}
