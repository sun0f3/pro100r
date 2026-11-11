use gpui::{point, px, Modifiers, TestAppContext};
use pro100r::app::startup::{StartupScreen, StartupView};
use pro100r::document::{CollisionMode, Project, Room, View};
use pro100r::io::storage;

/// Click the element with `selector`, converting its debug bounds to window
/// coordinates.
fn click(cx: &mut gpui::VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} must be painted"));
    let centre = bounds.center();
    cx.simulate_click(
        point(px(centre.x.as_f32()), px(centre.y.as_f32())),
        Modifiers::none(),
    );
    cx.run_until_parked();
}

/// The startup screen chooses between creating a project and opening one;
/// File > New in the editor returns to the new-project form. One test keeps
/// the `PRO100R_DATA_DIR` override race-free.
#[gpui::test]
fn the_startup_screen_chooses_between_creating_and_opening() {
    let dir = std::env::temp_dir().join("pro100r-startup-test");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| StartupView::new());
    cx.run_until_parked();

    let screen = |cx: &mut gpui::VisualTestContext| view_updated_screen(&view, cx);
    assert_eq!(screen(cx), StartupScreen::Choice);

    click(cx, "startup-create");
    assert_eq!(screen(cx), StartupScreen::Create);

    click(cx, "create-back");
    assert_eq!(screen(cx), StartupScreen::Choice);

    click(cx, "startup-open");
    assert_eq!(screen(cx), StartupScreen::Open);

    click(cx, "open-back");
    assert_eq!(screen(cx), StartupScreen::Choice);

    // Create a project through the form, then ask the editor for File > New.
    view.update(cx, |startup, cx| {
        startup.create_project("Тест", 4000.0, 3000.0, 2500.0, cx)
    });
    cx.run_until_parked();
    let editor = view
        .update(cx, |startup, _cx| startup.editor().cloned())
        .expect("creating a project must open the editor");

    editor.update(cx, |root, cx| root.request_new(cx));
    cx.run_until_parked();

    assert!(
        view.update(cx, |startup, _cx| startup.editor().is_none()),
        "File > New must close the editor"
    );
    assert_eq!(screen(cx), StartupScreen::Create);

    // A saved project shows up in the open list and loads into the editor.
    click(cx, "create-back");
    let room = Room::new(3000.0, 2000.0, 2500.0).unwrap();
    let saved = Project::new("Сохранённый", room);
    storage::save(&saved, View::Top, CollisionMode::Advanced).unwrap();
    view.update(cx, |_startup, cx| cx.notify());
    cx.run_until_parked();

    click(cx, "startup-open");
    assert_eq!(screen(cx), StartupScreen::Open);
    click(cx, "open-project-0");

    let editor = view
        .update(cx, |startup, _cx| startup.editor().cloned())
        .expect("clicking a saved project must open the editor");
    assert_eq!(
        editor.update(cx, |root, _cx| root.state.engine.project().name.clone()),
        "Сохранённый"
    );
    assert_eq!(
        editor.update(cx, |root, _cx| root.state.engine.view()),
        View::Top,
        "the saved session view must be restored"
    );

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}

fn view_updated_screen(
    view: &gpui::Entity<StartupView>,
    cx: &mut gpui::VisualTestContext,
) -> StartupScreen {
    view.update(cx, |startup, _cx| startup.screen())
}
