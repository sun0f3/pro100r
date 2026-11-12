use gpui::{point, px, Modifiers, MouseButton, TestAppContext};
use pro100r::app::root::RootView;
use pro100r::app::viewport::Gesture;
use pro100r::document::{Project, Room};
use pro100r::engine::Engine;
use pro100r::scene::describe::{SceneDescription, ScenePrimitive};

fn engine() -> Engine {
    Engine::new(Project::new(
        "Test",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ))
}

#[gpui::test]
fn the_application_paints_something() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let quads = cx.update(|window, _app| window.painted_quads());
    assert!(!quads.is_empty(), "the application must paint something");
}

#[gpui::test]
fn the_status_line_shows_the_view_and_collision_mode() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let text = view.update(cx, |v, _cx| v.status_text());
    assert!(text.contains("Perspective"), "status text was {text:?}");
    assert!(text.contains("Basic"), "status text was {text:?}");
}

/// The canvas has no intrinsic size: if it does not fill the viewport's
/// area, every projected point collapses onto one pixel line and the scene
/// renders black even though the paint callback runs.
#[gpui::test]
fn the_scene_projects_inside_a_measured_viewport() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let bounds = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured during paint");
    let size = (
        bounds.size.width.as_f32() as f64,
        bounds.size.height.as_f32() as f64,
    );
    assert!(
        size.0 > 100.0 && size.1 > 100.0,
        "the canvas must fill the viewport, not be {size:?}"
    );

    let (scene, camera) = view.update(cx, |v, _cx| {
        let mut options = pro100r::scene::describe::SceneOptions::new(v.state.engine.view());
        if let Some(index) = v.state.selected {
            options.selection.push(index);
        }
        options.hover = v.hover;
        let scene = SceneDescription::build(
            v.state.engine.project(),
            &v.state.camera,
            &v.state.conflicts,
            &options,
        );
        (scene, v.state.camera)
    });
    assert!(!scene.primitives.is_empty(), "the scene must not be empty");

    let mut span_y = (f64::MAX, f64::MIN);
    for primitive in &scene.primitives {
        let corners = match primitive {
            ScenePrimitive::Quad { corners, .. } => corners.to_vec(),
            ScenePrimitive::Line { from, to, .. } => vec![*from, *to],
        };
        for corner in corners {
            if let Some((_, y)) = camera.project(corner, size) {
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

/// The scene owns the whole window: the Dockers hang over it instead of
/// taking rows out of it (ADR-0001).
#[gpui::test]
fn the_scene_area_fills_the_window() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured during paint");
    let window = cx.update(|window, _app| window.viewport_size());
    assert_eq!(
        canvas.size.width.as_f32(),
        window.width.as_f32(),
        "the scene area must span the whole window width"
    );
    assert_eq!(
        canvas.size.height.as_f32(),
        window.height.as_f32(),
        "the scene area must span the whole window height"
    );
    assert_eq!(canvas.origin.x.as_f32(), 0.0);
    assert_eq!(canvas.origin.y.as_f32(), 0.0);
}

/// The Dockers paint after the scene area, so no amount of zoom can put the
/// scene on top of the Toolbar or the Status line.
#[gpui::test]
fn the_dockers_paint_over_the_scene_area() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let quads = cx.update(|window, _app| window.painted_quads());
    let window = cx.update(|window, _app| window.viewport_size());
    let scale = cx.update(|window, _app| window.scale_factor());
    let width = window.width.as_f32() * scale;
    let height = window.height.as_f32() * scale;
    let docker_height = pro100r::theme::Tokens::get().docker_h * scale;

    let scene = quads
        .iter()
        .position(|quad| {
            (quad.bounds.size.width.as_f32() - width).abs() < 0.5
                && (quad.bounds.size.height.as_f32() - height).abs() < 0.5
        })
        .expect("the scene area must paint a full-window background");

    let is_docker_bar = |quad: &&gpui::Quad, origin_y: f32| {
        (quad.bounds.origin.y.as_f32() - origin_y).abs() < 0.5
            && (quad.bounds.size.height.as_f32() - docker_height).abs() < 0.5
            && (quad.bounds.size.width.as_f32() - width).abs() < 0.5
    };
    assert!(
        quads
            .iter()
            .skip(scene + 1)
            .any(|quad| is_docker_bar(&quad, 0.0)),
        "the Toolbar must paint after the scene area"
    );
    assert!(
        quads
            .iter()
            .skip(scene + 1)
            .any(|quad| is_docker_bar(&quad, height - docker_height)),
        "the Status line must paint after the scene area"
    );
}

/// A click on the Toolbar still reaches its buttons, even though the Docker
/// blocks the pointer from the scene behind it. The File menu button sits
/// left of the Main and Dev tabs.
#[gpui::test]
fn a_click_on_the_toolbar_reaches_the_dev_tab() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let dev = cx
        .debug_bounds("toolbar-Dev")
        .expect("the Toolbar paints the Dev tab");
    let centre = dev.center();
    let at = point(px(centre.x.as_f32()), px(centre.y.as_f32()));

    assert_eq!(
        view.update(cx, |v, _cx| v.state.toolbar_tab),
        pro100r::app::ToolbarTab::Main,
        "Main starts active"
    );
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(
        view.update(cx, |v, _cx| v.state.toolbar_tab),
        pro100r::app::ToolbarTab::Dev,
        "the Dev tab must receive the click"
    );
    assert!(
        !view.update(cx, |v, _cx| v.state.show_shadows),
        "shadows start off"
    );
}

/// A wheel over a Docker must not reach the scene behind it.
#[gpui::test]
fn the_wheel_over_a_docker_does_not_zoom_the_scene() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let window = cx.update(|window, _app| window.viewport_size());
    let before = view.update(cx, |v, _cx| v.state.camera.distance);

    // The Toolbar's empty right-hand side: no button there, only the Docker.
    cx.simulate_event(scroll_at(point(px(window.width.as_f32() - 40.0), px(10.0))));
    let over_docker = view.update(cx, |v, _cx| v.state.camera.distance);
    assert_eq!(
        before, over_docker,
        "the Toolbar must swallow the wheel instead of zooming the scene"
    );

    // The same wheel over the scene does zoom, so this test would catch a
    // regression where nothing is blocked at all.
    cx.simulate_event(scroll_at(point(
        px(window.width.as_f32() / 2.0),
        px(window.height.as_f32() / 2.0),
    )));
    let over_scene = view.update(cx, |v, _cx| v.state.camera.distance);
    assert_ne!(
        over_docker, over_scene,
        "the scene must still zoom; the wheel did nothing at all"
    );
}

/// A pan released over a Docker must not keep panning afterwards.
#[gpui::test]
fn a_pan_released_over_a_docker_stops() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let window = cx.update(|window, _app| window.viewport_size());
    let centre = point(
        px(window.width.as_f32() / 2.0),
        px(window.height.as_f32() / 2.0),
    );
    let before = view.update(cx, |v, _cx| v.state.camera.target);

    cx.simulate_mouse_down(centre, MouseButton::Middle, Modifiers::none());
    cx.simulate_mouse_move(
        point(px(centre.x.as_f32() + 40.0), px(centre.y.as_f32() + 20.0)),
        MouseButton::Middle,
        Modifiers::none(),
    );
    let panned = view.update(cx, |v, _cx| v.state.camera.target);
    assert_ne!(before, panned, "the pan must move the camera");

    // Released over the Toolbar, which swallows the release and cancels the
    // gesture; the pointer then moves on with the button still held.
    cx.simulate_mouse_up(
        point(px(window.width.as_f32() - 40.0), px(10.0)),
        MouseButton::Middle,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(centre.x.as_f32() - 80.0), px(centre.y.as_f32() - 40.0)),
        MouseButton::Middle,
        Modifiers::none(),
    );
    let after = view.update(cx, |v, _cx| v.state.camera.target);
    assert_eq!(
        panned, after,
        "the pan must stop when released over a Docker"
    );
}

fn scroll_at(position: gpui::Point<gpui::Pixels>) -> gpui::ScrollEvent {
    gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Lines(gpui::point(0.0, 5.0)),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
        source: gpui::ScrollSource::Pointer,
    }
}

/// Fullscreen hides the Dockers and gives the scene the whole window.
#[gpui::test]
fn fullscreen_hides_the_dockers() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    view.update(cx, |v, cx| {
        v.toggle_fullscreen();
        cx.notify();
    });
    cx.run_until_parked();

    let quads = cx.update(|window, _app| window.painted_quads());
    let window = cx.update(|window, _app| window.viewport_size());
    let scale = cx.update(|window, _app| window.scale_factor());
    let width = window.width.as_f32() * scale;
    let height = window.height.as_f32() * scale;
    let docker_height = pro100r::theme::Tokens::get().docker_h * scale;
    assert!(
        !quads.iter().any(|quad| {
            (quad.bounds.size.height.as_f32() - docker_height).abs() < 0.5
                && (quad.bounds.size.width.as_f32() - width).abs() < 0.5
        }),
        "fullscreen must not paint a Docker band"
    );
    assert!(
        quads.iter().any(|quad| {
            (quad.bounds.size.width.as_f32() - width).abs() < 0.5
                && (quad.bounds.size.height.as_f32() - height).abs() < 0.5
        }),
        "the scene must still fill the window"
    );
}

/// The panel settings modal paints above the Dockers, never under them.
#[gpui::test]
fn the_settings_modal_paints_above_the_dockers() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    view.update(cx, |v, cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = Some(index);
        v.open_settings();
        assert!(v.state.settings.is_some(), "the modal must open");
        cx.notify();
    });
    cx.run_until_parked();

    let quads = cx.update(|window, _app| window.painted_quads());
    let window = cx.update(|window, _app| window.viewport_size());
    let scale = cx.update(|window, _app| window.scale_factor());
    let width = window.width.as_f32() * scale;
    let height = window.height.as_f32() * scale;
    let docker_height = pro100r::theme::Tokens::get().docker_h * scale;
    let is_full_window = |quad: &gpui::Quad| {
        (quad.bounds.size.width.as_f32() - width).abs() < 0.5
            && (quad.bounds.size.height.as_f32() - height).abs() < 0.5
    };
    let last_full_window = quads
        .iter()
        .rposition(is_full_window)
        .expect("something must cover the window");
    let last_docker = quads
        .iter()
        .rposition(|quad| {
            (quad.bounds.size.height.as_f32() - docker_height).abs() < 0.5
                && (quad.bounds.size.width.as_f32() - width).abs() < 0.5
        })
        .expect("the Dockers must be painted");
    assert!(
        last_full_window > last_docker,
        "the modal ({last_full_window}) must paint above the Dockers ({last_docker})"
    );
}

/// Fit Room frames the room inside the free area, not under the Dockers. The
/// fit animates, so the test lets the transition run out.
#[gpui::test]
fn fit_room_frames_the_room_inside_the_free_area() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let insets = pro100r::app::docker::insets(false);
    view.update(cx, |v, cx| {
        // Somewhere else entirely, so the fit has real work to do.
        v.state.camera.zoom(2.5);
        v.state.camera.pan(3000.0, 2000.0);
        v.fit_room(cx);
    });
    std::thread::sleep(std::time::Duration::from_millis(320));
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();

    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured");
    let viewport = (
        canvas.size.width.as_f32() as f64,
        canvas.size.height.as_f32() as f64,
    );
    let (_, free_height) = insets.free_size(viewport);
    let camera = view.update(cx, |v, _cx| v.state.camera);
    let room = view.update(cx, |v, _cx| v.state.engine.project().room);
    let plain = pro100r::scene::camera::Camera::for_view(
        pro100r::document::View::Perspective,
        &room,
        viewport,
    );
    assert!(
        camera.distance > plain.distance + 1.0,
        "Fit Room must frame the free area, not the whole window: {} vs {}",
        camera.distance,
        plain.distance
    );
    let mut span = (f64::MAX, f64::MIN);
    for corner in [
        pro100r::geometry::Vec3::new(0.0, 0.0, 0.0),
        pro100r::geometry::Vec3::new(4000.0, 3000.0, 2500.0),
        pro100r::geometry::Vec3::new(4000.0, 0.0, 0.0),
        pro100r::geometry::Vec3::new(0.0, 3000.0, 2500.0),
    ] {
        let (_, y) = camera
            .project(corner, viewport)
            .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
        assert!(
            y >= insets.top - 1.0,
            "corner {corner:?} hides under the Toolbar at y={y}"
        );
        assert!(
            y <= insets.top + free_height + 1.0,
            "corner {corner:?} hides under the Status line at y={y}"
        );
        span.0 = span.0.min(y);
        span.1 = span.1.max(y);
    }
    assert!(
        span.1 - span.0 <= free_height + 1.0,
        "the room spans {} px but the free area is only {free_height} px tall",
        span.1 - span.0
    );
}

/// The first measured frame is the fit the app really uses (StartupView opens
/// the editor with `RootView::new`): it must frame the free area, not the
/// window.
#[gpui::test]
fn the_first_measured_frame_fits_the_room_inside_the_free_area() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured");
    let viewport = (
        canvas.size.width.as_f32() as f64,
        canvas.size.height.as_f32() as f64,
    );
    // The app fits on the frame after the canvas is measured, because the
    // canvas prepaint requests an animation frame when its bounds appear.
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();

    let insets = pro100r::app::docker::insets(false);
    let (camera, room) = view.update(cx, |v, _cx| (v.state.camera, v.state.engine.project().room));
    let expected = pro100r::scene::camera::Camera::for_view_in(
        pro100r::document::View::Perspective,
        &room,
        viewport,
        insets,
    );
    assert!(
        (camera.distance - expected.distance).abs() < 0.01,
        "the first fit must use the Docker insets: {} vs {}",
        camera.distance,
        expected.distance
    );
    let (_, free_height) = insets.free_size(viewport);
    for corner in [
        pro100r::geometry::Vec3::new(0.0, 0.0, 0.0),
        pro100r::geometry::Vec3::new(4000.0, 3000.0, 2500.0),
        pro100r::geometry::Vec3::new(4000.0, 0.0, 0.0),
        pro100r::geometry::Vec3::new(0.0, 3000.0, 2500.0),
    ] {
        let (_, y) = camera
            .project(corner, viewport)
            .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
        assert!(
            y >= insets.top - 1.0 && y <= insets.top + free_height + 1.0,
            "corner {corner:?} leaves the free area at y={y}"
        );
    }
}

/// Switching to a standard view frames the room in the free area too.
#[gpui::test]
fn switching_to_a_standard_view_frames_the_room_inside_the_free_area() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured");
    let viewport = (
        canvas.size.width.as_f32() as f64,
        canvas.size.height.as_f32() as f64,
    );
    view.update(cx, |v, cx| v.set_view(pro100r::document::View::Front, cx));
    std::thread::sleep(std::time::Duration::from_millis(320));
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();

    let insets = pro100r::app::docker::insets(false);
    let (camera, room) = view.update(cx, |v, _cx| (v.state.camera, v.state.engine.project().room));
    let expected = pro100r::scene::camera::Camera::for_view_in(
        pro100r::document::View::Front,
        &room,
        viewport,
        insets,
    );
    assert!(
        (camera.distance - expected.distance).abs() < 0.01,
        "the view transition must use the Docker insets: {} vs {}",
        camera.distance,
        expected.distance
    );
}

/// A panel drag released over a Docker must stop: the Docker swallows the
/// release, so nothing else would end the gesture.
#[gpui::test]
fn a_panel_drag_released_over_a_docker_stops() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured");
    let viewport = (
        canvas.size.width.as_f32() as f64,
        canvas.size.height.as_f32() as f64,
    );
    // Let the first measured frame fit the camera, so the fit does not
    // overwrite the camera this test is about to move.
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();
    let window = cx.update(|window, _app| window.viewport_size());
    let (index, centre) = view.update(cx, |v, _cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(2000.0, 1500.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = Some(index);
        let panel = v.state.engine.panel(index).expect("the panel exists");
        let screen = v
            .state
            .camera
            .project(panel.aabb().center(), viewport)
            .expect("the panel must be visible");
        (index, screen)
    });
    let at = point(px(centre.0 as f32), px(centre.1 as f32));

    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(
        point(px(at.x.as_f32() + 40.0), px(at.y.as_f32() + 20.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    let dragged = view.update(cx, |v, _cx| v.state.engine.panel(index).unwrap().position);
    assert_ne!(
        pro100r::geometry::Vec3::new(2000.0, 1500.0, 8.0),
        dragged,
        "the drag must move the panel"
    );

    // Released over the Toolbar, then the pointer keeps moving with the
    // button still held.
    cx.simulate_mouse_up(
        point(px(window.width.as_f32() - 40.0), px(10.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(at.x.as_f32() - 60.0), px(at.y.as_f32() - 30.0)),
        MouseButton::Left,
        Modifiers::none(),
    );
    let after = view.update(cx, |v, _cx| v.state.engine.panel(index).unwrap().position);
    assert_eq!(
        dragged, after,
        "the drag must stop when released over a Docker"
    );
}

/// A click on a Docker must not reach the scene behind it, even where the
/// scene would answer it.
#[gpui::test]
fn a_click_on_a_docker_does_not_reach_the_panel_behind_it() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let canvas = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured");
    let viewport = (
        canvas.size.width.as_f32() as f64,
        canvas.size.height.as_f32() as f64,
    );
    let window = cx.update(|window, _app| window.viewport_size());
    // Let the first measured frame fit the camera, so the fit does not
    // overwrite the camera this test is about to move.
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();
    let insets = pro100r::app::docker::insets(false);
    // The Toolbar's empty right-hand side: no button there, so the click can
    // only be swallowed by the Docker itself.
    let band_x = (
        window.width.as_f32() as f64 - 300.0,
        window.width.as_f32() as f64 - 20.0,
    );

    // Zoom in so the panel is taller than the Docker band, then slide the
    // scene until the panel straddles the band's edge in that empty corner:
    // its top part is behind the Docker, its centre is visible below it.
    let (index, band_point, centre) = view.update(cx, |v, _cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(2000.0, 1500.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = None;
        v.state.camera.zoom(0.3);
        let target_x = (band_x.0 + band_x.1) / 2.0;
        for _ in 0..24 {
            let aabb = v
                .state
                .engine
                .panel(index)
                .expect("the panel exists")
                .aabb();
            let centre = v
                .state
                .camera
                .project(aabb.center(), viewport)
                .expect("the panel must be visible");
            if let Some(point) = band_point_over_panel(v, viewport, insets, band_x) {
                if centre.1 > insets.top + 4.0 {
                    return (index, point, centre);
                }
            }
            // Parallax makes the slide undershoot, so converge instead of
            // computing it once.
            let top = panel_corners(&aabb)
                .iter()
                .filter_map(|corner| v.state.camera.project(*corner, viewport))
                .map(|(_, y)| y)
                .fold(f64::MAX, f64::min);
            v.state
                .camera
                .pan_pixels(target_x - centre.0, insets.top / 2.0 - top, viewport);
        }
        panic!("the panel must be able to straddle the Toolbar band");
    });

    cx.simulate_click(
        point(px(band_point.0 as f32), px(band_point.1 as f32)),
        Modifiers::none(),
    );
    assert!(
        view.update(cx, |v, _cx| v.state.selected).is_none(),
        "the Toolbar must not pass the click to the panel behind it"
    );

    // The same panel is selectable through the scene just below the band, so
    // the assertion above is about the Docker, not about picking.
    cx.simulate_click(
        point(px(centre.0 as f32), px(centre.1 as f32)),
        Modifiers::none(),
    );
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selected),
        Some(index),
        "the panel must be selectable through the scene"
    );
}

/// The eight corners of a box, for projecting its screen extent.
fn panel_corners(aabb: &pro100r::geometry::Aabb) -> [pro100r::geometry::Vec3; 8] {
    let (min, max) = (aabb.min, aabb.max);
    [
        min,
        pro100r::geometry::Vec3::new(max.x, min.y, min.z),
        pro100r::geometry::Vec3::new(min.x, max.y, min.z),
        pro100r::geometry::Vec3::new(min.x, min.y, max.z),
        pro100r::geometry::Vec3::new(max.x, max.y, min.z),
        pro100r::geometry::Vec3::new(max.x, min.y, max.z),
        pro100r::geometry::Vec3::new(min.x, max.y, max.z),
        max,
    ]
}

/// A resize keeps the user's zoom: only the free area changes.
#[gpui::test]
fn a_resize_keeps_the_users_zoom() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let before = view.update(cx, |v, _cx| v.state.camera);
    cx.update(|window, _app| window.resize(gpui::size(px(900.0), px(700.0))));
    cx.run_until_parked();
    let after = view.update(cx, |v, _cx| v.state.camera);
    assert_eq!(
        before.distance, after.distance,
        "a resize must not refit the camera"
    );
    assert_eq!(
        before.target, after.target,
        "a resize must not move the view"
    );
}

/// A point inside the top Docker's band, within `x_range`, whose ray hits a
/// panel — in canvas-local pixels.
fn band_point_over_panel(
    view: &RootView,
    viewport: (f64, f64),
    insets: pro100r::scene::camera::ViewInsets,
    x_range: (f64, f64),
) -> Option<(f64, f64)> {
    let panels = view.state.engine.panels();
    let camera = &view.state.camera;
    let mut y = 4.0;
    while y < insets.top - 2.0 {
        let mut x = x_range.0;
        while x < x_range.1 {
            if pro100r::scene::pick::pick_panel_hit(panels, camera, viewport, (x, y)).is_some() {
                return Some((x, y));
            }
            x += 10.0;
        }
        y += 6.0;
    }
    None
}

/// Typing digits in the settings dialog edits the focused dimension and OK
/// applies it. This exercises the real key path, not just the state methods.
#[gpui::test]
fn typing_in_the_settings_dialog_edits_the_panel_dimension() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let index = view.update(cx, |v, cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = Some(index);
        v.open_settings();
        v.state
            .settings
            .as_mut()
            .expect("the modal must open")
            .focus_field(pro100r::app::settings::SettingsField::Length);
        cx.notify();
        index
    });
    cx.run_until_parked();

    cx.simulate_input("999");
    let typed = view.update(cx, |v, _cx| {
        v.state
            .settings
            .as_ref()
            .expect("the modal is open")
            .panel
            .length
    });
    assert_eq!(typed, 999.0, "the typed length must reach the working copy");

    view.update(cx, |v, cx| {
        v.confirm_settings();
        cx.notify();
    });
    let length = view.update(cx, |v, _cx| {
        v.state
            .engine
            .panel(index)
            .expect("the panel exists")
            .length
    });
    assert_eq!(length, 999.0, "OK must apply the typed dimension");
}

/// Dragging a side handle resizes exactly one dimension: the dragged side
/// moves, the opposite side and the other dimension stay fixed.
#[gpui::test]
fn dragging_a_side_handle_resizes_only_that_side() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    // Let the first measured frame fit the camera before placing the panel.
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();

    let (index, grab, outward, before) = view.update(cx, |v, _cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(2000.0, 1500.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = Some(index);
        let bounds = v.canvas_bounds.get().expect("the canvas is measured");
        let viewport = (
            bounds.size.width.as_f32() as f64,
            bounds.size.height.as_f32() as f64,
        );
        let panel = v
            .state
            .engine
            .panel(index)
            .expect("the panel exists")
            .clone();
        let centre = v
            .state
            .camera
            .project(panel.aabb().center(), viewport)
            .expect("the panel is visible");
        let handle = pro100r::app::root::ResizeHandle::for_panel(&panel, &v.state.camera)
            .into_iter()
            .find(|handle| handle.axes == vec![(pro100r::document::Axis::X, 1.0)])
            .expect("the +X side handle exists");
        let grab = v
            .state
            .camera
            .project(handle.position, viewport)
            .expect("the handle is visible");
        let (dx, dy) = (grab.0 - centre.0, grab.1 - centre.1);
        let length = (dx * dx + dy * dy).sqrt().max(1.0);
        let outward = (grab.0 + dx / length * 40.0, grab.1 + dy / length * 40.0);
        (
            index,
            grab,
            outward,
            (panel.length, panel.width, panel.aabb().min.x),
        )
    });

    cx.simulate_mouse_down(
        point(px(grab.0 as f32), px(grab.1 as f32)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_move(
        point(px(outward.0 as f32), px(outward.1 as f32)),
        MouseButton::Left,
        Modifiers::none(),
    );
    cx.simulate_mouse_up(
        point(px(outward.0 as f32), px(outward.1 as f32)),
        MouseButton::Left,
        Modifiers::none(),
    );

    let after = view.update(cx, |v, _cx| {
        let panel = v.state.engine.panel(index).expect("the panel exists");
        (panel.length, panel.width, panel.aabb().min.x)
    });
    assert!(
        after.0 > before.0,
        "the dragged side must grow the length: {before:?} -> {after:?}"
    );
    assert_eq!(
        after.1, before.1,
        "the other dimension must not change: {before:?} -> {after:?}"
    );
    assert_eq!(
        after.2,
        view.update(cx, |v, _cx| {
            v.state.engine.panel(index).unwrap().aabb().min.x
        }),
        "the opposite side stays fixed"
    );
}

/// Shift+click adds a panel to the selection; a plain click replaces it.
#[gpui::test]
fn shift_click_builds_a_multi_selection() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    view.update(cx, |_v, cx| cx.notify());
    cx.run_until_parked();

    let (a, b, pos_a, pos_b) = view.update(cx, |v, _cx| {
        let a = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(800.0, 800.0, 0.0),
            )
            .expect("first panel");
        let b = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(2400.0, 1600.0, 0.0),
            )
            .expect("second panel");
        v.state.clear_selection();
        let bounds = v.canvas_bounds.get().expect("the canvas is measured");
        let viewport = (
            bounds.size.width.as_f32() as f64,
            bounds.size.height.as_f32() as f64,
        );
        let pa = v
            .state
            .camera
            .project(v.state.engine.panel(a).unwrap().aabb().center(), viewport)
            .expect("first panel visible");
        let pb = v
            .state
            .camera
            .project(v.state.engine.panel(b).unwrap().aabb().center(), viewport)
            .expect("second panel visible");
        (a, b, pa, pb)
    });

    cx.simulate_click(
        point(px(pos_a.0 as f32), px(pos_a.1 as f32)),
        Modifiers::none(),
    );
    assert_eq!(view.update(cx, |v, _cx| v.state.selected), Some(a));
    assert_eq!(view.update(cx, |v, _cx| v.state.selection_count()), 1);

    cx.simulate_click(
        point(px(pos_b.0 as f32), px(pos_b.1 as f32)),
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selected),
        Some(b),
        "the shift-clicked panel becomes primary"
    );
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selection_count()),
        2,
        "shift-click adds to the selection"
    );

    // A plain click drops back to a single selection.
    cx.simulate_click(
        point(px(pos_a.0 as f32), px(pos_a.1 as f32)),
        Modifiers::none(),
    );
    assert_eq!(view.update(cx, |v, _cx| v.state.selection_count()), 1);
    assert_eq!(view.update(cx, |v, _cx| v.state.selected), Some(a));
}

/// The align Docker floats in the top-left corner only while more than one
/// panel is selected.
#[gpui::test]
fn the_align_docker_appears_only_for_a_multi_selection() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let (a, b) = view.update(cx, |v, cx| {
        let a = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("first panel");
        let b = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(2500.0, 1500.0, 0.0),
            )
            .expect("second panel");
        v.state.select_only(a);
        v.state.toggle_selection(b);
        cx.notify();
        (a, b)
    });
    cx.run_until_parked();

    let scale = cx.update(|window, _app| window.scale_factor());
    let quads = cx.update(|window, _app| window.painted_quads());
    let docker_top = (pro100r::theme::Tokens::get().docker_h + 8.0) * scale;
    let at_corner = |quads: &[gpui::Quad]| {
        quads.iter().any(|quad| {
            (quad.bounds.origin.x.as_f32() - 8.0 * scale).abs() < 1.0
                && (quad.bounds.origin.y.as_f32() - docker_top).abs() < 1.0
                && quad.bounds.size.width.as_f32() > 50.0 * scale
        })
    };
    assert!(at_corner(&quads), "the align Docker must float top-left");

    view.update(cx, |v, cx| {
        v.state.select_only(a);
        cx.notify();
    });
    cx.run_until_parked();
    let quads = cx.update(|window, _app| window.painted_quads());
    assert!(
        !at_corner(&quads),
        "the align Docker must disappear for a single selection"
    );
    assert_ne!(a, b);
}

/// Click the element with `selector`, converting its debug bounds to window
/// coordinates.
fn click_selector(cx: &mut gpui::VisualTestContext, selector: &'static str) {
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

/// The top menubar's File menu opens its dropdown, and Save As takes a typed
/// name. Escape closes each layer.
#[gpui::test]
fn the_file_menu_opens_and_save_as_takes_a_name() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    cx.run_until_parked();

    click_selector(cx, "toolbar-File");
    assert!(
        view.update(cx, |v, _cx| v.state.file_menu_open),
        "the File button must open the dropdown"
    );
    for item in ["file-new", "file-open", "file-save", "file-save-as"] {
        assert!(
            cx.debug_bounds(item).is_some(),
            "the dropdown must show {item}"
        );
    }

    click_selector(cx, "file-save-as");
    assert!(
        view.update(cx, |v, _cx| v.state.save_as.is_some()),
        "Save As must open its dialog"
    );
    assert!(
        view.update(cx, |v, _cx| !v.state.file_menu_open),
        "choosing an item must close the dropdown"
    );

    // The prefilled name is replaced by the first typed character.
    cx.simulate_input("Kitchen");
    let name = view.update(cx, |v, _cx| {
        v.state
            .save_as
            .as_ref()
            .expect("the dialog is open")
            .name
            .clone()
    });
    assert_eq!(name, "Kitchen", "typing must replace the prefilled name");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        view.update(cx, |v, _cx| v.state.save_as.is_none()),
        "Escape must close the Save As dialog"
    );

    // Open is also reachable from the menu and closes on Escape.
    click_selector(cx, "toolbar-File");
    click_selector(cx, "file-open");
    assert!(
        view.update(cx, |v, _cx| v.state.open_dialog),
        "Open must show the project list"
    );
    assert!(
        cx.debug_bounds("open-cancel").is_some(),
        "the Open dialog must offer Cancel"
    );
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(
        view.update(cx, |v, _cx| !v.state.open_dialog),
        "Escape must close the Open dialog"
    );

    // The keyboard shortcuts open the same UI.
    cx.simulate_keystrokes("cmd-o");
    assert!(
        view.update(cx, |v, _cx| v.state.open_dialog),
        "Cmd+O must open the Open dialog"
    );
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("cmd-shift-s");
    assert!(
        view.update(cx, |v, _cx| v.state.save_as.is_some()),
        "Shift+Cmd+S must open Save As"
    );
    cx.simulate_keystrokes("escape");

    // Open the dropdown again and dismiss it by clicking outside.
    click_selector(cx, "toolbar-File");
    assert!(view.update(cx, |v, _cx| v.state.file_menu_open));
    let window = cx.update(|window, _app| window.viewport_size());
    cx.simulate_click(
        point(
            px(window.width.as_f32() - 6.0),
            px(window.height.as_f32() - 6.0),
        ),
        Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(
        view.update(cx, |v, _cx| !v.state.file_menu_open),
        "a click outside must close the dropdown"
    );
}

/// A full-window modal owns the pointer: the Viewport behind it must not see
/// hover, clicks, drags, or scroll. Regression: the settings backdrop was an
/// absolutely positioned sibling of the Viewport but did not occlude, so a
/// click on a field also ran the Viewport's click handling and could select
/// or clear a panel behind the dialog.
#[gpui::test]
fn the_settings_modal_owns_pointer_input() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let index = view.update(cx, |v, cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.select_only(index);
        v.open_settings();
        assert!(v.state.settings.is_some(), "the modal must open");
        cx.notify();
        index
    });
    cx.run_until_parked();

    let backdrop = cx
        .debug_bounds("modal-backdrop")
        .expect("the modal backdrop must be painted");
    let field = cx
        .debug_bounds("value-Length")
        .expect("the Length value field must be painted");
    let outside_card = point(
        px(backdrop.origin.x.as_f32() + 8.0),
        px(backdrop.center().y.as_f32()),
    );
    let field_centre = point(px(field.center().x.as_f32()), px(field.center().y.as_f32()));

    // Control: without the modal the same point is live scene, and a click
    // there clears the selection. This keeps the assertions below honest.
    view.update(cx, |v, cx| {
        v.cancel_settings();
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_click(outside_card, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selected),
        None,
        "control: the backdrop point must be live scene while no modal is open"
    );

    view.update(cx, |v, cx| {
        v.state.select_only(index);
        v.open_settings();
        cx.notify();
    });
    cx.run_until_parked();

    // A click on the dimmed backdrop, outside the card, is not a scene click:
    // without occlusion it reaches the Viewport and clears the selection.
    cx.simulate_click(outside_card, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selected),
        Some(index),
        "a click on the modal backdrop must not reach the Viewport"
    );
    assert_eq!(
        view.update(cx, |v, _cx| v.interaction.clone()),
        Gesture::None,
        "the Viewport must not start a gesture under the modal"
    );

    // Clicking a field still works: the modal's controls are in front of the
    // occluding backdrop, and the click must not reach the Viewport.
    cx.simulate_click(field_centre, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.update(cx, |v, _cx| v.state.settings.as_ref().and_then(|s| s.focus)),
        Some(pro100r::app::settings::SettingsField::Length),
        "clicking a modal field must focus it"
    );
    assert_eq!(
        view.update(cx, |v, _cx| v.state.selected),
        Some(index),
        "clicking a modal field must not change the panel selection"
    );

    // Wheel input is blocked too: a modal locks the scene, rather than
    // letting it scroll/zoom behind the dialog.
    let camera = view.update(cx, |v, _cx| v.state.camera);
    cx.simulate_event(scroll_at(field_centre));
    cx.run_until_parked();
    assert_eq!(
        view.update(cx, |v, _cx| v.state.camera),
        camera,
        "the wheel over the modal must not zoom the Viewport"
    );
}

/// The real key path for the modifier ladder (ADR-0007): the arrows move the
/// selected panel 1 mm bare, 10 mm with Shift, and all the way to the limit
/// with Shift+Alt — always along the window's screen direction.
#[gpui::test]
fn keyboard_nudges_scale_with_shift_and_reach_the_limit_with_shift_alt() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let index = view.update(cx, |v, _cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.selected = Some(index);
        index
    });
    cx.run_until_parked();

    let position = |cx: &mut gpui::VisualTestContext| {
        view.update(cx, |v, _cx| v.state.engine.panel(index).unwrap().position)
    };

    cx.simulate_keystrokes("right");
    assert_eq!(position(cx).x, 1001.0, "a bare arrow moves 1 mm");

    cx.simulate_keystrokes("shift-right");
    assert_eq!(
        position(cx).x,
        1011.0,
        "Shift+arrow moves 10 mm, not to the limit"
    );

    cx.simulate_keystrokes("shift-alt-right");
    let panel = view.update(cx, |v, _cx| v.state.engine.panel(index).unwrap().clone());
    assert_eq!(
        panel.aabb().max.x,
        4000.0,
        "Shift+Alt+arrow stops flush with the far wall, got {:?}",
        panel.position
    );

    // The same ladder applies to WASD, which is an alias for the arrows.
    cx.simulate_keystrokes("shift-left");
    assert_eq!(
        position(cx).x,
        3690.0,
        "Shift+left must step back 10 mm from the limit"
    );
}

/// The panel settings modal resizes a dimension by typing into its value
/// field; the ±1/±10/±100 stepper buttons are gone. This pins the removal so
/// the modal cannot quietly grow the old control row back.
#[gpui::test]
fn the_settings_modal_has_no_dimension_stepper_buttons() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    view.update(cx, |v, cx| {
        let index = v
            .add_panel_at(
                pro100r::scene::pick::ActiveSurface::Floor,
                pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0),
            )
            .expect("the panel must be placed");
        v.state.select_only(index);
        v.open_settings();
        assert!(v.state.settings.is_some(), "the modal must open");
        cx.notify();
    });
    cx.run_until_parked();

    for selector in [
        "step-Length-Length-1",
        "step-Length-Length-100",
        "step-Width-Width-1",
        "step-Width-Width-100",
    ] {
        assert!(
            cx.debug_bounds(selector).is_none(),
            "the dimension stepper {selector} must not exist"
        );
    }
    assert!(
        cx.debug_bounds("value-Length").is_some(),
        "the keyboard-editable Length value must stay"
    );
}

/// The space around the Room is white, not the dark editor background: the
/// Viewport's full-window backdrop must match the Room's lit look.
#[gpui::test]
fn the_space_around_the_room_is_white() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let quads = cx.update(|window, _app| window.painted_quads());
    let window = cx.update(|window, _app| window.viewport_size());
    let scale = cx.update(|window, _app| window.scale_factor());
    let width = window.width.as_f32() * scale;
    let height = window.height.as_f32() * scale;

    let scene = quads
        .iter()
        .find(|quad| {
            (quad.bounds.size.width.as_f32() - width).abs() < 0.5
                && (quad.bounds.size.height.as_f32() - height).abs() < 0.5
        })
        .expect("the scene area must paint a full-window background");
    let color = scene
        .background
        .as_solid()
        .expect("the space must paint a solid colour")
        .to_rgb();
    assert!(
        color.r > 0.95 && color.g > 0.95 && color.b > 0.95 && color.a > 0.99,
        "the space around the Room must be white, got {color:?}"
    );
}
