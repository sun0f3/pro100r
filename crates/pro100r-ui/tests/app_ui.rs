//! The editor's acceptance tests, driven headlessly through egui.
//!
//! The harness paints the real frame; the assertions are about what the user
//! can see and do, addressed by component name. They cover the decisions in
//! the ADRs: the scene fills the window and the dockers hang over it
//! (ADR-0001), the camera fits the free area (ADR-0002/0003), a modal owns the
//! pointer (ADR-0006), and keyboard nudges scale (ADR-0007).

mod support;

use egui::{Key, Modifiers, PointerButton, Pos2, Vec2};
use pro100r_core::document::{Orientation, Panel, Project, Room, View};
use pro100r_core::geometry::Vec3;
use pro100r_core::scene::options::SceneOptions;
use pro100r_core::scene::pick::ActiveSurface;
use pro100r_core::scene::render::RenderScene;
use pro100r_core::scene::ContactMode;
use pro100r_core::theme::Tokens;
use pro100r_engine::Engine;
use pro100r_ui::app::shell::RootView;
use pro100r_ui::app::viewport::Gesture;
use pro100r_ui::app::ToolbarTab;
use support::{EditorHarness, SCREEN};

fn engine() -> Engine {
    Engine::new(Project::new(
        "Test",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ))
}

fn harness() -> EditorHarness {
    EditorHarness::new(RootView::new(engine()))
}

/// A harness with one panel placed on the floor, selected.
fn harness_with_panel() -> EditorHarness {
    let mut root = RootView::new(engine());
    root.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
        .expect("the panel must be placed");
    EditorHarness::new(root)
}

/// The window position of a world point, projected through the camera.
fn screen_of(harness: &EditorHarness, world: Vec3) -> Pos2 {
    let canvas = harness.app.canvas;
    let size = (canvas.width() as f64, canvas.height() as f64);
    let (x, y) = harness
        .app
        .state
        .camera
        .project(world, size)
        .expect("the point must be visible");
    canvas.min + Vec2::new(x as f32, y as f32)
}

#[test]
fn the_application_paints_something() {
    let h = harness();
    assert!(
        !h.last().shapes.is_empty(),
        "the application must paint something"
    );
}

#[test]
fn the_status_line_shows_the_view_and_collision_mode() {
    let h = harness();
    let text = h.app.status_text();
    assert!(text.contains("Perspective"), "status text was {text:?}");
    assert!(text.contains("Basic"), "status text was {text:?}");
}

/// The scene owns the whole window: the dockers hang over it instead of taking
/// rows out of it (ADR-0001).
#[test]
fn the_scene_area_fills_the_window() {
    let h = harness();
    let canvas = h.app.canvas;
    assert_eq!(canvas.size(), SCREEN, "the scene must fill the window");
    assert_eq!(canvas.min, Pos2::ZERO, "the scene starts at the origin");
}

/// The scene projects inside the measured viewport: if the canvas did not have
/// a real size, every projected point would collapse onto one line and the
/// scene would look black.
#[test]
fn the_scene_projects_inside_a_measured_viewport() {
    let h = harness();
    let size = (h.app.canvas.width() as f64, h.app.canvas.height() as f64);
    assert!(
        size.0 > 100.0 && size.1 > 100.0,
        "the canvas must fill the viewport, not be {size:?}"
    );
    let mut options = SceneOptions::new(h.app.state.engine.view());
    options.hover = h.app.hover;
    let scene = RenderScene::build(
        h.app.state.engine.project(),
        &h.app.state.camera,
        &h.app.state.conflicts,
        &options,
    );
    assert!(!scene.room.is_empty(), "the room must not be empty");
    let mut span_y = (f64::MAX, f64::MIN);
    for quad in &scene.room {
        for corner in quad.corners {
            if let Some((_, y)) = h.app.state.camera.project(corner, size) {
                span_y.0 = span_y.0.min(y);
                span_y.1 = span_y.1.max(y);
            }
        }
    }
    assert!(
        span_y.1 - span_y.0 > 100.0,
        "the scene collapses onto one line (y span {:?}) and looks black",
        span_y
    );
}

/// The space around the Room is painted with the active theme's space colour.
#[test]
fn the_space_around_the_room_follows_the_theme() {
    let h = harness();
    let space = pro100r_ui::ui_kit::rgb(Tokens::get().space);
    let painted = h.painted_rects();
    assert!(
        painted
            .iter()
            .any(|(rect, colour)| rect.size() == SCREEN && *colour == space),
        "the scene must paint the space colour over the whole window"
    );
}

/// The View menu exposes both themes as radio rows; switching is a command,
/// not a hidden setting.
#[test]
fn the_view_menu_offers_both_themes() {
    let mut h = harness();
    h.click("menubar-View");
    assert!(
        h.has("menu-view.theme.dark"),
        "the dark theme row must exist"
    );
    assert!(
        h.has("menu-view.theme.light"),
        "the light theme row must exist"
    );
}

/// The Inspector rail is persistent and its View row toggles it.
#[test]
fn the_inspector_rail_toggles_from_the_view_menu() {
    let mut h = harness_with_panel();
    assert!(h.has("inspector"), "the rail is docked by default");

    h.click("menubar-View");
    h.click("menu-view.inspector");
    h.frames(2);
    assert!(!h.has("inspector"), "the View row hides the rail");

    h.click("menubar-View");
    h.click("menu-view.inspector");
    h.frames(2);
    assert!(h.has("inspector"), "the View row restores the rail");
}

/// The Inspector's Edit button opens the PropertyManager for the selection.
#[test]
fn the_inspector_opens_the_property_manager() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frames(2);
    assert!(h.has("inspector-edit"), "the rail offers editing");
    h.click("inspector-edit");
    assert!(
        h.app.state.settings.is_some(),
        "Edit Panel opens the PropertyManager"
    );
}

/// The dockers paint after the scene area, so no amount of zoom can put the
/// scene on top of the app bar or the status bar.
#[test]
fn the_dockers_paint_over_the_scene_area() {
    let h = harness();
    let rects = h.painted_rects();
    let space = pro100r_ui::ui_kit::rgb(Tokens::get().space);
    let scene_index = rects
        .iter()
        .rposition(|(rect, colour)| rect.size() == SCREEN && *colour == space)
        .expect("the scene area must paint a full-window background");
    let tokens = Tokens::get();
    let app_bar_is_painted_after = rects.iter().skip(scene_index + 1).any(|(rect, _)| {
        (rect.size().x - SCREEN.x).abs() < 0.5
            && (rect.size().y - tokens.app_bar_h).abs() < 0.5
            && rect.min.y.abs() < 0.5
    });
    assert!(
        app_bar_is_painted_after,
        "the app bar must paint after the scene area"
    );
    let status_is_painted_after = rects.iter().skip(scene_index + 1).any(|(rect, _)| {
        (rect.size().x - SCREEN.x).abs() < 0.5
            && (rect.size().y - tokens.status_h).abs() < 0.5
            && (rect.max.y - SCREEN.y).abs() < 0.5
    });
    assert!(
        status_is_painted_after,
        "the status bar must paint after the scene area"
    );
}

/// The component map: every docked component of the workbench exists.
#[test]
fn every_component_of_the_workbench_is_painted() {
    let h = harness();
    for id in [
        "app-bar",
        "command-manager",
        "feature-manager",
        "heads-up",
        "inspector",
        "status-bar",
        "viewport",
    ] {
        assert!(h.has(id), "the shell must paint {id}: {:?}", h.ids());
    }
    for id in [
        "menubar-File",
        "menubar-Edit",
        "menubar-View",
        "menubar-Insert",
        "ribbon-tab-Model",
        "ribbon-tab-View",
        "hud-view.fit",
    ] {
        assert!(h.has(id), "the shell must paint {id}: {:?}", h.ids());
    }
}

/// A click on the CommandManager reaches its buttons, even though the ribbon
/// hangs over the scene: the docker owns the pointer over its own rectangle.
#[test]
fn a_click_on_the_command_manager_reaches_the_view_tab() {
    let mut h = harness();
    assert_eq!(
        h.app.state.toolbar_tab,
        ToolbarTab::Model,
        "Model starts active"
    );
    h.click("ribbon-tab-View");
    assert_eq!(
        h.app.state.toolbar_tab,
        ToolbarTab::View,
        "the View tab must receive the click"
    );
    assert!(!h.app.state.show_shadows, "shadows start off");
    h.click("ribbon-display.shadows");
    assert!(h.app.state.show_shadows, "the View tab's toggle must work");
}

#[test]
fn the_ribbon_has_the_model_and_view_tabs() {
    let h = harness();
    assert!(h.has("ribbon-tab-Model"));
    assert!(h.has("ribbon-tab-View"));
    assert!(!h.has("ribbon-tab-Main"), "Main is renamed to Model");
    assert!(!h.has("ribbon-tab-Dev"), "Dev is gone");
    assert!(!h.has("menubar-Tools"), "the Tools menu is gone");
}

#[test]
fn the_view_tab_holds_the_scene_settings() {
    let mut h = harness();
    h.click("ribbon-tab-View");
    assert!(!h.app.state.show_shadows, "shadows start off");
    h.click("ribbon-display.shadows");
    assert!(h.app.state.show_shadows);
    h.click("ribbon-display.contacts.off");
    assert!(h.app.state.contact_mode == ContactMode::Off);
}

/// A wheel over a docker must not reach the scene behind it.
#[test]
fn the_wheel_over_a_docker_does_not_zoom_the_scene() {
    let mut h = harness();
    let before = h.app.state.camera.distance;
    // The ribbon's empty right-hand side: no button there, only the docker.
    h.wheel_at(Pos2::new(SCREEN.x - 40.0, 70.0), 60.0);
    assert_eq!(
        before, h.app.state.camera.distance,
        "the ribbon must swallow the wheel instead of zooming the scene"
    );
    // The same wheel over the scene does zoom, so the test would catch a
    // regression where nothing is blocked at all.
    h.wheel_at(Pos2::new(SCREEN.x / 2.0, SCREEN.y / 2.0), 60.0);
    assert!(
        (h.app.state.camera.distance - before).abs() > 1e-6,
        "the scene must zoom when the wheel is over it"
    );
}

/// A camera pan released over a docker ends there: the release never reaches
/// the viewport, so the docker has to cancel the gesture.
#[test]
fn a_pan_released_over_a_docker_stops() {
    let mut h = harness();
    let start = Pos2::new(SCREEN.x / 2.0, SCREEN.y / 2.0);
    let over_ribbon = Pos2::new(SCREEN.x / 2.0, 60.0);
    h.press_at(start, PointerButton::Middle, Modifiers::NONE);
    assert_eq!(h.app.interaction, pro100r_ui::app::viewport::Gesture::Pan);
    for step in 1..=4 {
        let t = step as f32 / 4.0;
        let pos = start + (over_ribbon - start) * t;
        h.run(vec![egui::Event::PointerMoved(pos)]);
    }
    h.release_at(over_ribbon, PointerButton::Middle, Modifiers::NONE);
    assert_eq!(
        h.app.interaction,
        Gesture::None,
        "the gesture must end when the pointer is released over a docker"
    );
}

/// Fullscreen hides every docker: the scene takes the whole window.
#[test]
fn fullscreen_hides_the_dockers() {
    let mut h = harness();
    h.app.toggle_fullscreen();
    h.frame();
    for id in [
        "app-bar",
        "command-manager",
        "status-bar",
        "feature-manager",
    ] {
        assert!(!h.has(id), "{id} must be hidden in fullscreen");
    }
    assert!(h.has("viewport"), "the scene stays");
    assert_eq!(
        h.app.insets(egui::Rect::from_min_size(Pos2::ZERO, SCREEN)),
        pro100r_core::scene::camera::ViewInsets::default(),
        "fullscreen leaves the whole window free"
    );
    h.app.toggle_fullscreen();
    h.frame();
    assert!(h.has("command-manager"), "the dockers come back");
}

/// The first measured frame fits the room inside the free area the dockers
/// leave, so the model never hides under the chrome.
#[test]
fn the_first_measured_frame_fits_the_room_inside_the_free_area() {
    let h = harness();
    assert_room_inside_free_area(&h);
}

/// `Fit Room` keeps the room clear of the dockers.
#[test]
fn fit_room_frames_the_room_inside_the_free_area() {
    let mut h = harness();
    // Zoom far in, then fit.
    h.wheel_at(Pos2::new(SCREEN.x / 2.0, SCREEN.y / 2.0), -900.0);
    h.app.fit_room();
    h.frames(40);
    assert_room_inside_free_area(&h);
}

/// A standard view animates the camera and frames the room.
#[test]
fn switching_to_a_standard_view_frames_the_room_inside_the_free_area() {
    let mut h = harness();
    h.click("hud-view.top");
    h.frames(40);
    assert_eq!(h.app.state.engine.view(), View::Top);
    assert_room_inside_free_area(&h);
}

/// Every corner of the room projects inside the free area between the
/// dockers.
fn assert_room_inside_free_area(h: &EditorHarness) {
    let insets = h.app.insets(egui::Rect::from_min_size(Pos2::ZERO, SCREEN));
    let free = insets.free_size((SCREEN.x as f64, SCREEN.y as f64));
    let room = h.app.state.engine.project().room;
    let max = room.bounds().max;
    for corner in [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(max.x, 0.0, 0.0),
        Vec3::new(0.0, max.y, max.z),
    ] {
        let (_, y) = h
            .app
            .state
            .camera
            .project(corner, (SCREEN.x as f64, SCREEN.y as f64))
            .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
        assert!(
            y >= insets.top - 1.0,
            "corner {corner:?} hides under the top chrome at y={y}"
        );
        assert!(
            y <= insets.top + free.1 + 1.0,
            "corner {corner:?} hides under the bottom chrome at y={y}"
        );
    }
}

/// A click on a panel in the scene selects it, and a click on empty space
/// clears the selection.
#[test]
fn a_click_on_a_panel_selects_it_and_empty_space_clears_it() {
    let mut h = harness_with_panel();
    h.app.state.clear_selection();
    h.frame();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let pos = screen_of(&h, centre);
    h.click_at(pos);
    assert_eq!(
        h.app.state.selected,
        Some(0),
        "the click must select the panel"
    );

    // The bottom-left corner of the scene is behind the FeatureManager, so use
    // empty space on the right of the scene instead.
    h.click_at(Pos2::new(
        SCREEN.x - Tokens::get().inspector_w - 20.0,
        SCREEN.y - 60.0,
    ));
    assert_eq!(
        h.app.state.selected, None,
        "empty space clears the selection"
    );
}

/// A Shift+click adds a panel to the multi-selection.
#[test]
fn shift_click_builds_a_multi_selection() {
    let mut h = harness_with_panel();
    h.app
        .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
        .expect("a second panel must be placed");
    h.frame();
    let first = h.app.state.engine.panel(0).unwrap().aabb().center();
    let first = screen_of(&h, first);
    h.click_at(first);
    assert_eq!(h.app.state.selection_count(), 1);

    let second = h.app.state.engine.panel(1).unwrap().aabb().center();
    let second = screen_of(&h, second);
    h.click_at_with(second, Modifiers::SHIFT);
    assert_eq!(
        h.app.state.selection_count(),
        2,
        "Shift+click must extend the selection"
    );
    assert_eq!(h.app.state.selected, Some(1), "the last click is primary");
}

/// The align card appears only for a multi-selection, and aligning moves the
/// other selected panels to the primary panel's face.
#[test]
fn the_align_card_appears_only_for_a_multi_selection() {
    let mut h = harness_with_panel();
    assert!(!h.has("align-bottom"), "no align card for a single panel");

    h.app
        .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
        .expect("a second panel must be placed");
    let mut raised = h.app.state.engine.panel(1).unwrap().clone();
    raised.position.z = 300.0;
    h.app
        .state
        .engine
        .replace_panel(1, raised, pro100r_engine::EditKind::Properties);
    h.app.state.select_only(0);
    h.app.state.toggle_selection(1);
    h.frame();

    assert!(h.has("align-bottom"), "the align card must appear");
    h.click("align-bottom");
    let primary_bottom = h.app.state.engine.panel(1).unwrap().aabb().min.z;
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().aabb().min.z,
        primary_bottom,
        "Align Bottom must line the other panel up with the primary"
    );
}

/// The PropertyManager's wood tile switches the panel's decor on and off.
#[test]
fn the_property_manager_switches_the_panel_decor() {
    use pro100r_core::decor::{FLAT, WOOD};
    let mut h = harness_with_panel();
    h.app.open_settings();
    h.frames(2);
    assert!(h.has("decor-wood"), "the wood tile must be painted");

    h.click("decor-wood");
    h.click("settings-ok");
    h.frame();
    assert_eq!(h.app.state.engine.panel(0).unwrap().decor, WOOD);

    h.app.open_settings();
    h.frames(2);
    h.click("decor-flat");
    h.click("settings-ok");
    h.frame();
    assert_eq!(h.app.state.engine.panel(0).unwrap().decor, FLAT);
}

/// Double-clicking a panel opens the PropertyManager; typing a dimension and
/// confirming applies it to the panel.
#[test]
fn typing_in_the_property_manager_edits_the_panel_dimension() {
    let mut h = harness_with_panel();
    h.app.open_settings();
    h.frames(2);
    assert!(h.has("settings-ok"), "the PropertyManager must be painted");
    assert!(h.has("value-Length"), "the Length field must be painted");

    h.replace_text("value-Length", "999");
    h.click("settings-ok");
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().length,
        999.0,
        "the typed dimension must be applied"
    );
}

/// The PropertyManager has no dimension stepper buttons: values are typed.
#[test]
fn the_property_manager_has_no_dimension_stepper_buttons() {
    let mut h = harness_with_panel();
    h.app.open_settings();
    h.frames(2);
    let steppers: Vec<String> = h
        .ids()
        .into_iter()
        .filter(|id| id.starts_with("step-"))
        .collect();
    assert!(
        steppers.is_empty(),
        "the PropertyManager must not paint dimension steppers, got {steppers:?}"
    );
}

/// A modal owns the pointer: a click where a panel is drawn behind the dialog
/// must not change the selection (ADR-0006).
#[test]
fn the_property_manager_owns_pointer_input() {
    let mut h = harness_with_panel();
    h.app.open_settings();
    h.frames(2);
    assert!(h.app.state.settings.is_some(), "the dialog must be open");
    assert_eq!(h.app.state.selected, Some(0));
    // A click on the scene behind the dialog (bottom right of the window,
    // outside the card) must not select or clear anything.
    h.click_at(Pos2::new(
        SCREEN.x - Tokens::get().inspector_w - 20.0,
        SCREEN.y - 60.0,
    ));
    assert_eq!(
        h.app.state.selected,
        Some(0),
        "a click behind the modal must not reach the scene"
    );
}

/// Dragging the selected panel moves it, and the move is one undoable edit.
#[test]
fn dragging_a_panel_moves_it() {
    let mut h = harness_with_panel();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let from = screen_of(&h, centre);
    h.click_at(from);
    h.drag_from_to(from, from + Vec2::new(90.0, 0.0), PointerButton::Primary);
    let moved = h.app.state.engine.panel(0).unwrap().aabb().center();
    assert!(
        (moved.x - centre.x).abs() > 1.0 || (moved.y - centre.y).abs() > 1.0,
        "the drag must move the panel: {centre:?} -> {moved:?}"
    );
    assert!(h.app.state.engine.can_undo(), "the move must be undoable");
}

/// The first right-click of a drag forks the panel: the source goes back to
/// where the drag started and a copy keeps the drag under the cursor. The fork
/// phase lives inside the drag, so later clicks stamp instead.
#[test]
fn first_right_click_forks_the_panel_back_to_its_start() {
    let mut h = harness_with_panel();
    let start = h.app.state.engine.panel(0).unwrap().position;
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    let to = from + Vec2::new(90.0, 0.0);
    h.press_move(from, to, PointerButton::Primary);
    let dragged = h.app.state.engine.panel(0).unwrap().position;
    assert_ne!(dragged, start, "the drag must move the panel first");

    h.press_at(to, PointerButton::Secondary, Modifiers::NONE);
    assert!(
        h.app.state.context_menu.is_none(),
        "the clone gesture must not open the context menu"
    );
    assert_eq!(
        h.app.state.engine.panels().len(),
        2,
        "the fork leaves one copy"
    );
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().position,
        start,
        "the source returns to where the drag started"
    );
    assert_eq!(
        h.app.state.engine.panel(1).unwrap().position,
        dragged,
        "the copy stays under the cursor"
    );
    assert_eq!(
        h.app.state.selected,
        Some(1),
        "the copy is what the user drags now"
    );
    assert_eq!(
        h.app.interaction,
        Gesture::Drag {
            index: 1,
            anchor_panel: h.app.state.engine.panel(1).unwrap().clone(),
            anchor_hit: match &h.app.interaction {
                Gesture::Drag { anchor_hit, .. } => *anchor_hit,
                _ => unreachable!(),
            },
            anchors: vec![(1, h.app.state.engine.panel(1).unwrap().clone())],
            panels_before: 1,
            source: pro100r_ui::app::viewport::DragSource::Copy,
        },
        "the drag continues on the copy"
    );
    h.release_at(to, PointerButton::Secondary, Modifiers::NONE);

    // The source stays behind; the copy keeps following the pointer.
    let further = to + Vec2::new(40.0, 0.0);
    h.run(vec![egui::Event::PointerMoved(further)]);
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().position,
        start,
        "the source must stay at the drag start"
    );
    assert_ne!(
        h.app.state.engine.panel(1).unwrap().position,
        dragged,
        "the copy must keep moving"
    );
    h.release_at(further, PointerButton::Primary, Modifiers::NONE);
}

/// After the fork, every further right-click stamps a copy where the panel in
/// hand is: one drag can leave many panels.
#[test]
fn later_right_clicks_stamp_copies_under_the_cursor() {
    let mut h = harness_with_panel();
    let start = h.app.state.engine.panel(0).unwrap().position;
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    let to = from + Vec2::new(90.0, 0.0);
    h.press_move(from, to, PointerButton::Primary);
    h.press_at(to, PointerButton::Secondary, Modifiers::NONE);
    h.release_at(to, PointerButton::Secondary, Modifiers::NONE);
    assert_eq!(h.app.state.engine.panels().len(), 2, "the fork");

    // Stamp one copy at the new position...
    let to2 = to + Vec2::new(50.0, 0.0);
    h.run(vec![egui::Event::PointerMoved(to2)]);
    let in_hand = h.app.state.engine.panel(1).unwrap().position;
    h.press_at(to2, PointerButton::Secondary, Modifiers::NONE);
    h.release_at(to2, PointerButton::Secondary, Modifiers::NONE);
    assert_eq!(
        h.app.state.engine.panels().len(),
        3,
        "a click after the fork stamps"
    );
    assert_eq!(
        h.app.state.engine.panel(2).unwrap().position,
        in_hand,
        "the stamp lands where the panel in hand is"
    );

    // ...and another one further along.
    let to3 = to2 + Vec2::new(50.0, 0.0);
    h.run(vec![egui::Event::PointerMoved(to3)]);
    let in_hand = h.app.state.engine.panel(1).unwrap().position;
    h.press_at(to3, PointerButton::Secondary, Modifiers::NONE);
    h.release_at(to3, PointerButton::Secondary, Modifiers::NONE);
    assert_eq!(
        h.app.state.engine.panels().len(),
        4,
        "one drag can stamp many copies"
    );
    assert_eq!(
        h.app.state.engine.panel(3).unwrap().position,
        in_hand,
        "every stamp lands under the cursor"
    );
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().position,
        start,
        "the forked source never moves again"
    );
    h.release_at(to3, PointerButton::Primary, Modifiers::NONE);
}

/// A whole drag is one undo step: the pointer moves through many frames, but
/// the operation list gains a single entry.
#[test]
fn one_drag_is_one_undo_step() {
    let mut h = harness_with_panel();
    let start = h.app.state.engine.panel(0).unwrap().position;
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    let to = from + Vec2::new(120.0, 40.0);
    h.drag_from_to(from, to, PointerButton::Primary);
    let dropped = h.app.state.engine.panel(0).unwrap().position;
    assert_ne!(dropped, start, "the drag must move the panel");

    h.app.undo();
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().position,
        start,
        "one undo must put the whole drag back, not step through its frames"
    );
    h.app.undo();
    assert!(
        h.app.state.engine.panel(0).is_none(),
        "the drag covered exactly one undo step: the creation is next"
    );
}

/// The fork records the copy as one step; the copy's own drag after the fork
/// is a second one.
#[test]
fn a_fork_is_one_undo_step_for_the_copy() {
    let mut h = harness_with_panel();
    let start = h.app.state.engine.panel(0).unwrap().position;
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    let to = from + Vec2::new(90.0, 0.0);
    h.press_move(from, to, PointerButton::Primary);
    h.press_at(to, PointerButton::Secondary, Modifiers::NONE);
    h.release_at(to, PointerButton::Secondary, Modifiers::NONE);
    let forked = h.app.state.engine.panel(1).unwrap().position;

    // Move the copy on before dropping it: that is a second edit.
    let further = to + Vec2::new(60.0, 0.0);
    h.run(vec![egui::Event::PointerMoved(further)]);
    assert_ne!(
        h.app.state.engine.panel(1).unwrap().position,
        forked,
        "the copy follows the pointer"
    );
    h.release_at(further, PointerButton::Primary, Modifiers::NONE);

    h.app.undo();
    assert!(
        h.app.state.engine.panel(1).is_some(),
        "the first undo takes the copy back to its fork position"
    );
    assert_eq!(h.app.state.engine.panel(1).unwrap().position, forked);
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().position,
        start,
        "the source never left its place"
    );

    h.app.undo();
    assert!(
        h.app.state.engine.panel(1).is_none(),
        "the next undo removes the forked copy"
    );
    assert_eq!(h.app.state.engine.panel(0).unwrap().position, start);
}

/// A panel drag released over a docker stops there instead of staying stuck.
#[test]
fn a_panel_drag_released_over_a_docker_stops() {
    let mut h = harness_with_panel();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let from = screen_of(&h, centre);
    h.click_at(from);
    let over_ribbon = Pos2::new(SCREEN.x / 2.0, 60.0);
    h.press_move(from, over_ribbon, PointerButton::Primary);
    h.release_at(over_ribbon, PointerButton::Primary, Modifiers::NONE);
    assert_eq!(
        h.app.interaction,
        Gesture::None,
        "the drag must end when released over a docker"
    );
}

/// A click on a docker does not reach the panel behind it: the selection is
/// untouched even when a panel is painted under the ribbon.
#[test]
fn a_click_on_a_docker_does_not_reach_the_panel_behind_it() {
    let mut h = harness_with_panel();
    h.app.state.clear_selection();
    h.frame();
    // A click in the middle of the scene would select the panel; the same
    // click on the ribbon must not.
    h.click("ribbon-tab-View");
    assert_eq!(
        h.app.state.selected, None,
        "the ribbon swallows the click instead of selecting a panel"
    );
}

/// Dragging a side handle resizes exactly one dimension and keeps the opposite
/// face fixed.
#[test]
fn dragging_a_side_handle_resizes_only_that_side() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    let handle = h.app.resize_handles().into_iter().next().expect("a handle");
    let (axis, sign) = handle.axes[0];
    let before = h.app.state.engine.panel(0).unwrap().aabb();
    let from = screen_of(&h, handle.position);
    let ahead = handle.position + Vec3::ZERO.with_component(axis.index(), sign * 120.0);
    let to = screen_of(&h, ahead);
    h.click_at(screen_of(&h, before.center()));
    h.drag_from_to(from, to, PointerButton::Primary);
    let after = h.app.state.engine.panel(0).unwrap().aabb();
    let changed = (after.size() - before.size()).length() > 1e-6;
    assert!(changed, "the handle drag must resize the panel");
    let sizes_before = before.size();
    let sizes_after = after.size();
    let changed_axes = [axis.index(), handle.normal.index()]
        .into_iter()
        .chain((0..3).filter(|i| *i != axis.index() && *i != handle.normal.index()))
        .filter(|i| (sizes_before.component(*i) - sizes_after.component(*i)).abs() > 1e-6)
        .count();
    assert_eq!(
        changed_axes, 1,
        "a side handle resizes exactly one dimension"
    );
}

/// A handle resize is one undo step too, not one per frame.
#[test]
fn one_resize_drag_is_one_undo_step() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    let handle = h.app.resize_handles().into_iter().next().expect("a handle");
    let (axis, sign) = handle.axes[0];
    let before = h.app.state.engine.panel(0).unwrap().aabb().size();
    let from = screen_of(&h, handle.position);
    let ahead = handle.position + Vec3::ZERO.with_component(axis.index(), sign * 120.0);
    let to = screen_of(&h, ahead);
    h.drag_from_to(from, to, PointerButton::Primary);
    let stretched = h.app.state.engine.panel(0).unwrap().aabb().size();
    assert_ne!(stretched, before, "the handle drag must resize the panel");

    h.app.undo();
    assert_eq!(
        h.app.state.engine.panel(0).unwrap().aabb().size(),
        before,
        "one undo must put the whole resize back"
    );
}

/// A right-click during a side-handle drag cancels the resize: the panel takes
/// its start size back and no context menu opens.
#[test]
fn right_click_during_a_side_handle_drag_cancels_the_resize() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    let handle = h.app.resize_handles().into_iter().next().expect("a handle");
    let (axis, sign) = handle.axes[0];
    let before = h.app.state.engine.panel(0).unwrap().aabb();
    let from = screen_of(&h, handle.position);
    let ahead = handle.position + Vec3::ZERO.with_component(axis.index(), sign * 120.0);
    let to = screen_of(&h, ahead);
    h.press_move(from, to, PointerButton::Primary);
    let stretched = h.app.state.engine.panel(0).unwrap().aabb();
    assert!(
        (stretched.size() - before.size()).length() > 1e-6,
        "the handle drag must resize the panel first"
    );

    h.press_at(to, PointerButton::Secondary, Modifiers::NONE);
    assert!(
        h.app.state.context_menu.is_none(),
        "a right-click that cancels a resize must not open the context menu"
    );
    assert_eq!(h.app.interaction, Gesture::None, "the resize must end");
    let after = h.app.state.engine.panel(0).unwrap().aabb();
    assert!(
        (after.size() - before.size()).length() < 1e-6,
        "the panel must take its start size back: {:?} vs {:?}",
        after.size(),
        before.size()
    );
    assert!(
        (after.min - before.min).length() < 1e-6,
        "both faces must return"
    );
}

/// The FeatureManager selects a panel by name; double-clicking opens the
/// PropertyManager.
#[test]
fn the_feature_manager_selects_a_panel() {
    let mut h = harness_with_panel();
    h.app.state.clear_selection();
    h.frame();
    assert!(h.has("feature-panel-0"), "the tree must list the panel");
    h.click("feature-panel-0");
    assert_eq!(h.app.state.selected, Some(0), "the tree selects the panel");
    // Let egui's click history expire, so the next two clicks are a
    // double-click rather than a triple click (egui counts three clicks within
    // 0.6 s as a triple).
    h.wait(0.8);
    h.double_click("feature-panel-0");
    h.frames(2);
    assert!(
        h.app.state.settings.is_some(),
        "double-clicking the tree opens the PropertyManager"
    );
}

/// The FeatureManager filter narrows the tree to matching panel names.
#[test]
fn the_feature_filter_narrows_the_tree() {
    let mut h = harness_with_panel();
    h.app
        .add_panel_at(ActiveSurface::Floor, Vec3::new(3000.0, 1500.0, 0.0))
        .expect("the second panel must be placed");
    h.frames(2);
    assert!(h.has("feature-filter"), "the tree carries a filter field");

    h.replace_text("feature-filter", "Panel 2");
    h.frames(2);
    assert!(
        !h.has("feature-panel-0"),
        "the non-matching panel is filtered out"
    );
    assert!(
        h.has("feature-panel-1"),
        "the matching panel stays in the tree"
    );
}

/// The command ribbon dispatches through the command table: Add Panel arms,
/// Delete removes the selected panel.
#[test]
fn the_ribbon_dispatches_panel_commands() {
    let mut h = harness();
    h.click("ribbon-panel.add");
    assert!(
        h.app.state.arming_add_panel,
        "the Add Panel command must arm placement"
    );
    h.click("ribbon-panel.add");
    assert!(!h.app.state.arming_add_panel, "a second click disarms");

    let mut h = harness_with_panel();
    h.click("ribbon-edit.delete");
    assert_eq!(h.app.state.engine.panels().len(), 0, "Delete must delete");
    h.click("ribbon-edit.undo");
    assert_eq!(
        h.app.state.engine.panels().len(),
        1,
        "Undo must restore the panel"
    );
}

/// Keyboard nudges follow the ladder: 1 mm bare, 10 mm with Shift, and
/// Shift+Alt to the limit; Cmd combinations are shortcuts, not movements.
#[test]
fn keyboard_nudges_scale_with_shift_and_reach_the_limit_with_shift_alt() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();

    let start = h.app.state.engine.panel(0).unwrap().position;
    h.key(Key::ArrowRight, Modifiers::NONE);
    let fine = h.app.state.engine.panel(0).unwrap().position - start;
    assert!(
        (fine.length() - 1.0).abs() < 1e-6,
        "a bare arrow moves one millimetre, moved {fine:?}"
    );

    h.app.state.clear_selection();
    h.app.state.select_only(0);
    h.app.undo();
    h.frame();
    let start = h.app.state.engine.panel(0).unwrap().position;
    h.key(Key::ArrowRight, Modifiers::SHIFT);
    let coarse = h.app.state.engine.panel(0).unwrap().position - start;
    assert!(
        (coarse.length() - 10.0).abs() < 1e-6,
        "Shift makes the nudge ten millimetres, moved {coarse:?}"
    );

    let start = h.app.state.engine.panel(0).unwrap().position;
    h.key(Key::ArrowRight, Modifiers::SHIFT | Modifiers::ALT);
    let limit = h.app.state.engine.panel(0).unwrap().position - start;
    assert!(
        limit.length() > coarse.length() * 2.0,
        "Shift+Alt travels to the limit, moved {limit:?}"
    );
}

/// Q and E add the two depth directions to the WASD set: Q pushes the Panel
/// toward the viewer, E away from it, along the same view depth the camera
/// looks down (ADR-0007).
#[test]
fn q_and_e_nudge_along_the_view_depth() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    let forward = h.app.state.camera.view_direction();

    let start = h.app.state.engine.panel(0).unwrap().position;
    h.key(Key::Q, Modifiers::NONE);
    let toward = h.app.state.engine.panel(0).unwrap().position - start;
    assert!(
        (toward.length() - 1.0).abs() < 1e-6,
        "Q moves one millimetre, moved {toward:?}"
    );
    assert!(
        toward.dot(forward) < 0.0,
        "Q must move toward the viewer, moved {toward:?} against {forward:?}"
    );

    let start = h.app.state.engine.panel(0).unwrap().position;
    h.key(Key::E, Modifiers::SHIFT);
    let away = h.app.state.engine.panel(0).unwrap().position - start;
    assert!(
        (away.length() - 10.0).abs() < 1e-6,
        "Shift+E moves ten millimetres, moved {away:?}"
    );
    assert!(
        away.dot(forward) > 0.0,
        "E must move away from the viewer, moved {away:?} along {forward:?}"
    );
}

/// A cabinet seen front-on: two 18 mm sides with a 400 mm shelf hanging
/// between them, the shelf selected. In the Front view the shelf's length runs
/// across the clear opening, so R has 91 mm to reach on each side (ADR-0014).
fn cabinet_harness() -> EditorHarness {
    let mut engine = Engine::new(Project::new(
        "Cabinet",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ));
    engine.set_view(View::Front);
    for panel in [side_panel(1000.0), shelf(1300.0), side_panel(1600.0)] {
        engine.add_panel(panel);
    }
    let mut root = RootView::new(engine);
    root.state.select_only(1);
    EditorHarness::new(root)
}

/// An 18 mm cabinet side: length up Z, thickness along X.
fn side_panel(x: f64) -> Panel {
    let mut panel = Panel::new(
        Vec3::new(x, 1500.0, 350.0),
        Orientation::LengthAlongZWidthAlongY,
    );
    panel.length = 700.0;
    panel.width = 500.0;
    panel.thickness = 18.0;
    panel
}

/// A 400 mm shelf across X, leaving a 91 mm gap on each side.
fn shelf(center_x: f64) -> Panel {
    let mut panel = Panel::new(
        Vec3::new(center_x, 1500.0, 650.0),
        Orientation::LengthAlongX,
    );
    panel.length = 400.0;
    panel.width = 500.0;
    panel.thickness = 18.0;
    panel
}

/// R stretches the selected panel out to its perpendicular neighbours in the
/// main plane of the view, and the whole reach is one undo step.
#[test]
fn r_stretches_the_selected_panel_out_to_its_neighbours() {
    let mut h = cabinet_harness();
    h.frame();
    let before = h.app.state.engine.panel(1).unwrap().clone();
    assert!(
        (before.length - 400.0).abs() < 1e-6,
        "fixture: the shelf leaves a gap on each side"
    );

    h.key(Key::R, Modifiers::NONE);
    let stretched = h.app.state.engine.panel(1).unwrap();
    assert!(
        (stretched.length - 582.0).abs() < 1e-6,
        "R spans the clear opening, got {}",
        stretched.length
    );
    assert!((stretched.aabb().min.x - 1009.0).abs() < 1e-6);
    assert!((stretched.aabb().max.x - 1591.0).abs() < 1e-6);
    assert_eq!(stretched.width, before.width, "the other side is untouched");

    h.app.undo();
    h.frame();
    assert_eq!(
        h.app.state.engine.panel(1).unwrap(),
        &before,
        "the whole reach is one undo step"
    );
}

/// A press that reaches no further records nothing, so holding R does not fill
/// the undo history with empty commands.
#[test]
fn r_against_the_neighbours_records_nothing() {
    let mut h = cabinet_harness();
    h.key(Key::R, Modifiers::NONE);
    h.key(Key::R, Modifiers::NONE);
    h.app.undo();
    h.frame();
    assert!(
        (h.app.state.engine.panel(1).unwrap().length - 400.0).abs() < 1e-6,
        "the second press must not add an undo step"
    );
}

/// One press stretches every selected panel to its own neighbours, in one undo
/// step: the tool exists to fix a run of shelves at once.
#[test]
fn r_stretches_every_selected_panel_in_one_step() {
    let mut h = cabinet_harness();
    let mut second = shelf(1300.0);
    second.position.z = 300.0;
    let second_index = h.app.state.engine.add_panel(second);
    h.app.state.select_only(1);
    h.app.state.toggle_selection(second_index);
    h.frame();
    assert_eq!(h.app.state.selection_count(), 2, "fixture: two shelves");

    h.key(Key::R, Modifiers::NONE);
    for index in [1, second_index] {
        let shelf = h.app.state.engine.panel(index).unwrap();
        assert!(
            (shelf.length - 582.0).abs() < 1e-6,
            "panel {index} spans the opening, got {}",
            shelf.length
        );
    }
    h.app.undo();
    h.frame();
    for index in [1, second_index] {
        assert!(
            (h.app.state.engine.panel(index).unwrap().length - 400.0).abs() < 1e-6,
            "one undo restores panel {index}"
        );
    }
}

/// The command table makes Extend Panel reachable without the keyboard: the
/// ribbon button dispatches it, and the panel's right-click menu offers it.
#[test]
fn the_ribbon_and_the_panel_menu_offer_extend() {
    let mut h = cabinet_harness();
    h.frame();
    assert!(h.has("ribbon-panel.extend"), "the ribbon names the command");
    h.click("ribbon-panel.extend");
    assert!(
        (h.app.state.engine.panel(1).unwrap().length - 582.0).abs() < 1e-6,
        "the ribbon button stretches the selection"
    );

    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    let center = h.app.state.engine.panel(0).unwrap().aabb().center();
    h.right_click_at(screen_of(&h, center));
    assert!(
        h.has("context-extend-panel"),
        "the panel menu offers Extend to Neighbours"
    );
}

/// The File menu opens and Save As takes a name: the whole point of the data
/// driven menu bar.
#[test]
fn the_file_menu_opens_and_save_as_takes_a_name() {
    let dir = std::env::temp_dir().join("pro100r-egui-ui-files");
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::env::set_var("PRO100R_DATA_DIR", &dir);

    let mut h = harness();
    h.click("menubar-File");
    assert!(h.has("menu-file.save-as"), "the File menu must open");
    h.click("menu-file.save-as");
    assert!(
        h.app.state.save_as.is_some(),
        "Save As must open the dialog"
    );
    h.replace_text("save-as-field", "Кухня");
    h.click("save-as-confirm");
    assert_eq!(
        h.app.state.engine.project().name,
        "Кухня",
        "Save As must rename the project"
    );
    assert!(h.app.state.save_as.is_none(), "the dialog must close");
    assert!(pro100r_core::io::storage::project_path("Кухня").exists());

    std::env::remove_var("PRO100R_DATA_DIR");
    std::fs::remove_dir_all(&dir).ok();
}

/// Resizing a panel must not re-fit the camera: the user's zoom survives the
/// gesture.
#[test]
fn a_resize_keeps_the_users_zoom() {
    let mut h = harness_with_panel();
    h.app.state.select_only(0);
    h.frame();
    // Zoom in, then resize: the camera distance must not change.
    h.wheel_at(Pos2::new(SCREEN.x / 2.0, SCREEN.y / 2.0), -400.0);
    let zoomed = h.app.state.camera.distance;
    h.frames(2);

    let handle = h.app.resize_handles().into_iter().next().expect("a handle");
    let (axis, sign) = handle.axes[0];
    let from = screen_of(&h, handle.position);
    let to = screen_of(
        &h,
        handle.position + Vec3::ZERO.with_component(axis.index(), sign * 100.0),
    );
    let before = h.app.state.engine.panel(0).unwrap().clone();
    h.drag_from_to(from, to, PointerButton::Primary);
    let after = h.app.state.engine.panel(0).unwrap().clone();
    assert!(
        (after.length - before.length).abs() > 1e-6 || (after.width - before.width).abs() > 1e-6,
        "the handle drag must resize the panel"
    );
    assert_eq!(
        h.app.state.camera.distance, zoomed,
        "a resize must keep the user's zoom"
    );
}

/// The PropertyManager paints above the dockers: its card is painted after the
/// ribbon, so a dialog can never be hidden by chrome.
#[test]
fn the_property_manager_paints_above_the_dockers() {
    let mut h = harness_with_panel();
    h.app.open_settings();
    h.frames(2);
    let dialog = h.rect("property-manager");
    let ribbon = h.rect("command-manager");
    let rects = h.painted_rects();
    let index_of = |target: egui::Rect| {
        rects.iter().rposition(|(rect, _)| {
            rect.min.distance(target.min) < 1.0 && rect.max.distance(target.max) < 1.0
        })
    };
    let dialog_index = index_of(dialog).expect("the dialog card must be painted");
    let ribbon_index = index_of(ribbon).expect("the ribbon must be painted");
    assert!(
        dialog_index > ribbon_index,
        "the dialog (at {dialog_index}) must paint after the ribbon (at {ribbon_index})"
    );
}

/// Right-clicking a panel opens the panel menu, and "Hide Temporarily" takes
/// it out of the viewport and out of the selection while keeping it in the
/// document.
#[test]
fn right_clicking_a_panel_hides_it_temporarily() {
    let mut h = harness_with_panel();
    h.app.state.clear_selection();
    h.frame();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let pos = screen_of(&h, centre);
    h.right_click_at(pos);

    assert_eq!(
        h.app.state.selected,
        Some(0),
        "right-clicking a panel selects it"
    );
    assert!(
        h.has("context-menu"),
        "the context menu must open: {:?}",
        h.ids()
    );
    assert!(
        h.has("context-hide-panel"),
        "the panel menu must offer Hide Temporarily"
    );

    h.click("context-hide-panel");
    assert!(h.app.state.hidden.contains(&0), "the panel must be hidden");
    assert_eq!(
        h.app.state.selected, None,
        "a hidden panel leaves the selection"
    );
    assert_eq!(
        h.app.state.engine.panels().len(),
        1,
        "it stays in the document"
    );
    assert!(
        !h.has("context-hide-panel"),
        "the menu must close after the command"
    );
    assert!(
        h.app.status_text().contains("Hidden: 1"),
        "the status bar reports the hidden count"
    );
}

/// Right-clicking empty viewport space offers to restore every hidden panel.
#[test]
fn right_clicking_empty_space_restores_all_hidden_panels() {
    let mut root = RootView::new(engine());
    root.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
        .expect("the first panel must be placed");
    root.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
        .expect("the second panel must be placed");
    root.hide_panel(0);
    root.hide_panel(1);
    let mut h = EditorHarness::new(root);
    assert_eq!(h.app.hidden_count(), 2);

    h.right_click_at(Pos2::new(
        SCREEN.x - Tokens::get().inspector_w - 20.0,
        SCREEN.y - 60.0,
    ));
    assert!(
        h.has("context-menu"),
        "empty space must open a context menu: {:?}",
        h.ids()
    );
    assert!(
        h.has("context-show-all"),
        "the viewport menu must offer to restore hidden panels"
    );

    h.click("context-show-all");
    assert_eq!(h.app.hidden_count(), 0, "every hidden panel comes back");
    assert_eq!(h.app.state.engine.panels().len(), 2);
}

/// The design tree's eye column hides and restores a panel without selecting
/// it.
#[test]
fn the_dock_eye_hides_and_restores_a_panel() {
    let mut h = harness_with_panel();
    h.app.state.clear_selection();
    h.frame();
    assert!(h.has("feature-eye-0"), "each panel row carries an eye");

    h.click("feature-eye-0");
    assert!(
        h.app.state.hidden.contains(&0),
        "the eye must hide the panel"
    );
    assert_eq!(
        h.app.state.selected, None,
        "clicking the eye must not select the panel"
    );

    assert!(
        h.has("feature-eye-0"),
        "the row and its crossed eye stay in the tree"
    );
    h.click("feature-eye-0");
    assert!(
        !h.app.state.hidden.contains(&0),
        "clicking the crossed eye restores the panel"
    );
}

/// A hidden panel is invisible to the viewport: it cannot be clicked, it has
/// no resize handles, and it is not drawn in the render scene.
#[test]
fn a_hidden_panel_is_not_picked_in_the_viewport() {
    let mut h = harness_with_panel();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let pos = screen_of(&h, centre);

    h.app.hide_panel(0);
    h.frame();
    // The scene no longer contains the panel.
    let mut options = SceneOptions::new(h.app.state.engine.view());
    options.hidden = h.app.state.hidden.iter().copied().collect();
    let scene = RenderScene::build(
        h.app.state.engine.project(),
        &h.app.state.camera,
        &h.app.state.conflicts,
        &options,
    );
    assert!(scene.panels.is_empty(), "a hidden panel is not drawn");

    h.click_at(pos);
    assert_eq!(
        h.app.state.selected, None,
        "a hidden panel cannot be picked in the scene"
    );

    // The tree still selects it, but a hidden panel shows no handles.
    h.click("feature-panel-0");
    assert_eq!(h.app.state.selected, Some(0));
    assert!(
        h.app.resize_handles().is_empty(),
        "a hidden panel has no resize handles"
    );
}

/// Escape closes the context menu before it clears the selection.
#[test]
fn escape_closes_the_context_menu() {
    let mut h = harness_with_panel();
    let centre = h.app.state.engine.panel(0).unwrap().aabb().center();
    let pos = screen_of(&h, centre);
    h.right_click_at(pos);
    assert!(h.has("context-menu"));

    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.has("context-menu"), "Escape must dismiss the menu");
    assert_eq!(
        h.app.state.selected,
        Some(0),
        "closing the menu must not clear the selection"
    );
}

/// With nothing hidden, the restore row is greyed out and does nothing: the
/// menu stays open instead of acting on a disabled command.
#[test]
fn a_disabled_restore_row_does_not_act() {
    let mut h = harness_with_panel();
    h.right_click_at(Pos2::new(
        SCREEN.x - Tokens::get().inspector_w - 20.0,
        SCREEN.y - 60.0,
    ));
    assert!(h.has("context-show-all"), "the row is still listed");
    assert_eq!(h.app.hidden_count(), 0);

    h.click("context-show-all");
    assert_eq!(h.app.hidden_count(), 0, "the disabled row does nothing");
    assert!(
        h.has("context-menu"),
        "a disabled row must leave the menu open"
    );
}

/// Right-clicking one panel of a multi-selection acts on the whole selection,
/// not just the primary panel.
#[test]
fn right_clicking_a_multi_selection_hides_every_selected_panel() {
    let mut h = harness_with_panel();
    h.app
        .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
        .expect("a second panel must be placed");
    h.frame();

    let first = h.app.state.engine.panel(0).unwrap().aabb().center();
    h.click_at(screen_of(&h, first));
    let second = h.app.state.engine.panel(1).unwrap().aabb().center();
    h.click_at_with(screen_of(&h, second), Modifiers::SHIFT);
    assert_eq!(h.app.state.selection_count(), 2, "both panels are selected");

    // Right-click one of the selected panels: the menu covers the group.
    h.right_click_at(screen_of(&h, second));
    assert!(h.has("context-hide-panel"));
    h.click("context-hide-panel");

    assert_eq!(
        h.app.hidden_count(),
        2,
        "the menu hides the whole selection, not just the right-clicked panel"
    );
    assert_eq!(
        h.app.state.selection_count(),
        0,
        "the hidden group leaves the selection"
    );
    assert!(
        h.app.status_text().contains("Hidden: 2"),
        "the status bar reports both hidden panels"
    );
}

/// A harness with two floor panels grouped into one group. The group is the
/// current selection.
fn grouped_harness() -> EditorHarness {
    let mut h = harness_with_panel();
    h.app
        .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
        .expect("a second panel must be placed");
    h.frame();
    let first = h.app.state.engine.panel(0).unwrap().aabb().center();
    h.click_at(screen_of(&h, first));
    let second = h.app.state.engine.panel(1).unwrap().aabb().center();
    h.click_at_with(screen_of(&h, second), Modifiers::SHIFT);
    assert_eq!(
        h.app.state.selection_count(),
        2,
        "fixture: both panels are selected"
    );
    h.key(Key::G, Modifiers::COMMAND);
    h.frame();
    assert_eq!(
        h.app.state.engine.groups().len(),
        1,
        "fixture: the selection became a group"
    );
    h
}

#[test]
fn cmd_g_groups_the_selection_and_shift_cmd_g_ungroups() {
    let mut h = grouped_harness();
    let id = h.app.state.engine.groups()[0].id;
    assert_eq!(h.app.state.engine.group_members(id), vec![0, 1]);
    assert!(h.app.state.engine.panel(0).unwrap().group.is_some());
    assert!(h.app.state.engine.panel(1).unwrap().group.is_some());

    h.key(
        Key::G,
        Modifiers {
            command: true,
            shift: true,
            ..Modifiers::NONE
        },
    );
    assert!(
        h.app.state.engine.groups().is_empty(),
        "Shift+Cmd+G dissolves the group"
    );
    assert!(h.app.state.engine.panel(0).unwrap().group.is_none());

    h.app.undo();
    assert_eq!(
        h.app.state.engine.group_members(id),
        vec![0, 1],
        "undo restores the group and its membership"
    );
}

#[test]
fn clicking_a_grouped_panel_selects_the_whole_group() {
    let mut h = grouped_harness();
    h.app.state.clear_selection();
    h.frame();

    let first = h.app.state.engine.panel(0).unwrap().aabb().center();
    h.click_at(screen_of(&h, first));
    assert_eq!(
        h.app.state.selection_count(),
        2,
        "a plain click selects every panel of the group"
    );
    assert_eq!(
        h.app.state.selected,
        Some(0),
        "the clicked panel is the primary"
    );
    assert!(
        h.app.selected_group().is_some(),
        "the selection is recognised as a group"
    );
}

#[test]
fn dragging_a_group_moves_every_member_by_one_delta() {
    let mut h = grouped_harness();
    let before_first = h.app.state.engine.panel(0).unwrap().position;
    let before_second = h.app.state.engine.panel(1).unwrap().position;
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    h.drag_from_to(from, from + Vec2::new(90.0, 0.0), PointerButton::Primary);

    let first = h.app.state.engine.panel(0).unwrap().position - before_first;
    let second = h.app.state.engine.panel(1).unwrap().position - before_second;
    assert!(
        first.length() > 1.0 || second.length() > 1.0,
        "the drag must move the group"
    );
    assert!(
        (first - second).length() < 1e-6,
        "both members move by the same delta: {first:?} vs {second:?}"
    );
}

/// A group drag forks every member: the group goes back to where the drag
/// started, and standalone copies of its members continue the drag.
#[test]
fn right_click_during_a_group_drag_forks_every_member() {
    let mut h = grouped_harness();
    let starts: Vec<Vec3> = (0..2)
        .map(|index| h.app.state.engine.panel(index).unwrap().position)
        .collect();
    let from = screen_of(&h, h.app.state.engine.panel(0).unwrap().aabb().center());
    h.click_at(from);
    let to = from + Vec2::new(90.0, 0.0);
    h.press_move(from, to, PointerButton::Primary);
    let dragged: Vec<Vec3> = (0..2)
        .map(|index| h.app.state.engine.panel(index).unwrap().position)
        .collect();
    let id = h.app.state.engine.groups()[0].id;

    h.press_at(to, PointerButton::Secondary, Modifiers::NONE);
    assert!(
        h.app.state.context_menu.is_none(),
        "the fork must not open the context menu"
    );
    assert_eq!(
        h.app.state.engine.panels().len(),
        4,
        "every dragged member leaves a copy"
    );
    for (index, start) in starts.iter().enumerate() {
        assert_eq!(
            h.app.state.engine.panel(index).unwrap().position,
            *start,
            "member {index} of the group returns to its start"
        );
    }
    let mut copies: Vec<Vec3> = (2..4)
        .map(|index| h.app.state.engine.panel(index).unwrap().position)
        .collect();
    copies.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut expected = dragged.clone();
    expected.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(copies, expected, "the copies are under the cursor");
    for index in 2..4 {
        assert!(
            h.app.state.engine.panel(index).unwrap().group.is_none(),
            "a copy joins no group"
        );
    }
    assert_eq!(
        h.app.state.engine.group_members(id),
        vec![0, 1],
        "the group keeps its members"
    );
    let selection = h.app.state.selected_indices();
    assert!(
        selection.iter().all(|index| (2..4).contains(index)),
        "the copies are the selection now: {selection:?}"
    );
}

#[test]
fn dragging_a_group_handle_stretches_the_panels_inside() {
    let mut h = grouped_harness();
    let id = h.app.state.engine.groups()[0].id;
    let before_group = h
        .app
        .state
        .engine
        .group_aabb(id)
        .expect("the group has a box");
    let before_lengths = [
        h.app.state.engine.panel(0).unwrap().length,
        h.app.state.engine.panel(1).unwrap().length,
    ];
    let handle = h
        .app
        .resize_handles()
        .into_iter()
        .find(|handle| {
            handle.axes[0].0 == pro100r_core::document::Axis::X && handle.axes[0].1 > 0.0
        })
        .expect("the floor panels stretch along X");
    let (axis, sign) = handle.axes[0];
    let from = screen_of(&h, handle.position);
    let ahead = handle.position + Vec3::ZERO.with_component(axis.index(), sign * 120.0);
    let to = screen_of(&h, ahead);
    h.drag_from_to(from, to, PointerButton::Primary);

    let after_group = h
        .app
        .state
        .engine
        .group_aabb(id)
        .expect("the group still has a box");
    assert!(
        after_group.size().x > before_group.size().x + 1.0,
        "the group box grows: {} -> {}",
        before_group.size().x,
        after_group.size().x
    );
    for (index, before) in before_lengths.iter().enumerate() {
        let after = h.app.state.engine.panel(index).unwrap().length;
        assert!(
            after > *before + 0.5,
            "panel {index} lengthens: {before} -> {after}"
        );
        assert!(after > 0.0, "the panel keeps a positive size");
    }
}

#[test]
fn the_feature_manager_folds_a_group_and_its_eye_hides_every_member() {
    let mut h = grouped_harness();
    h.frames(2);
    let id = h.app.state.engine.groups()[0].id.get();
    let group_row = format!("feature-group-{id}");
    let toggle = format!("feature-group-toggle-{id}");
    let eye = format!("feature-eye-group-{id}");
    assert!(h.has(&group_row), "the group has a tree row");
    assert!(h.has(&toggle), "the group row has a disclosure triangle");
    assert!(h.has("feature-panel-0"), "the members are listed");

    h.click(&toggle);
    assert!(h.has(&group_row), "the group row itself stays");
    assert!(
        !h.has("feature-panel-0"),
        "collapsing the group hides its members"
    );
    h.click(&toggle);
    assert!(
        h.has("feature-panel-0"),
        "expanding shows the members again"
    );

    h.click(&eye);
    assert_eq!(h.app.hidden_count(), 2, "the group eye hides every member");
    h.click(&eye);
    assert_eq!(
        h.app.hidden_count(),
        0,
        "the group eye restores every member"
    );
}

/// Selecting a group raises the align Docker; it must float over the viewport,
/// not over the FeatureManager that shows the group's row.
#[test]
fn the_align_docker_does_not_cover_the_feature_manager() {
    let mut h = grouped_harness();
    h.frames(2);
    let align = h.rect("align-docker");
    let feature = h.rect("feature-manager");
    assert!(
        !align.intersects(feature),
        "the align docker at {align:?} must clear the tree at {feature:?}"
    );
}

/// Double-clicking a group row opens its settings; confirming the name is an
/// undoable rename, like a panel rename in the PropertyManager.
#[test]
fn a_group_rename_from_the_feature_manager_is_undoable() {
    let mut h = grouped_harness();
    h.frames(2);
    let id = h.app.state.engine.groups()[0].id;
    let row = format!("feature-group-{}", id.get());

    // Let egui's click history expire: the fixture already clicked twice.
    h.wait(0.8);
    h.double_click(&row);
    assert!(
        h.has("group-settings"),
        "double-clicking the group opens its settings"
    );
    h.replace_text("group-name", "Cabinet");
    h.click("group-settings-ok");
    assert!(!h.has("group-settings"), "OK closes the settings");
    assert_eq!(h.app.state.engine.group(id).unwrap().name, "Cabinet");

    h.app.undo();
    h.frame();
    assert_eq!(
        h.app.state.engine.group(id).unwrap().name,
        "Group 1",
        "undo restores the previous name"
    );
}

#[test]
fn an_empty_group_name_keeps_the_settings_open() {
    let mut h = grouped_harness();
    h.frames(2);
    let id = h.app.state.engine.groups()[0].id;
    let row = format!("feature-group-{}", id.get());

    // Let egui's click history expire: the fixture already clicked twice.
    h.wait(0.8);
    h.double_click(&row);
    h.replace_text("group-name", "   ");
    h.click("group-settings-ok");
    assert!(
        h.has("group-settings"),
        "the settings stay open while the name is empty"
    );
    assert_eq!(h.app.state.engine.group(id).unwrap().name, "Group 1");
}

#[test]
fn escape_cancels_a_group_rename() {
    let mut h = grouped_harness();
    h.frames(2);
    let id = h.app.state.engine.groups()[0].id;
    let row = format!("feature-group-{}", id.get());

    // Let egui's click history expire: the fixture already clicked twice.
    h.wait(0.8);
    h.double_click(&row);
    h.replace_text("group-name", "Cabinet");
    h.key(Key::Escape, Modifiers::NONE);
    assert!(!h.has("group-settings"), "Escape closes the settings");
    assert_eq!(h.app.state.engine.group(id).unwrap().name, "Group 1");
}

/// The name field takes the focus with the whole name selected, so opening the
/// dialog and typing replaces the old name without a click.
#[test]
fn the_group_name_field_is_ready_to_type_over() {
    let mut h = grouped_harness();
    h.frames(2);
    let id = h.app.state.engine.groups()[0].id;
    let row = format!("feature-group-{}", id.get());

    h.wait(0.8);
    h.double_click(&row);
    h.run(vec![egui::Event::Text("Cabinet".into())]);
    h.click("group-settings-ok");
    assert_eq!(h.app.state.engine.group(id).unwrap().name, "Cabinet");
}
