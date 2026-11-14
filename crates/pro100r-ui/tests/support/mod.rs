#![allow(dead_code)] // The harness serves every test binary; each uses a subset.

//! A headless driver for the egui front end.
//!
//! The harness runs the real frame function — the same code the window runs —
//! into an `egui::Context` with no display. Tests address components by the
//! names they publish into the widget registry, so they click "the Dev tab",
//! not a pixel: a layout change does not rewrite every test, but a component
//! that disappears does fail them.

use egui::{Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};
use pro100r_ui::app::shell::RootView;
use pro100r_ui::app::startup::StartupView;
use pro100r_ui::ui_kit::registry;

/// The window the harness drives. A wide window keeps the ribbon and the
/// heads-up card from wrapping, like a normal desktop window.
pub const SCREEN: Vec2 = Vec2::new(1280.0, 860.0);

/// A view that can paint one frame: the editor or the startup screen.
pub trait Frame {
    fn frame(&mut self, ctx: &egui::Context);
}

impl Frame for RootView {
    fn frame(&mut self, ctx: &egui::Context) {
        self.ui(ctx);
    }
}

impl Frame for StartupView {
    fn frame(&mut self, ctx: &egui::Context) {
        self.ui(ctx);
    }
}

/// The headless window.
pub struct Harness<T: Frame> {
    pub ctx: egui::Context,
    pub app: T,
    /// Painted time, advanced one frame at a time.
    time: f64,
    /// The last painted frame's output.
    last: Option<FullOutput>,
    /// The modifier state the window reports for the next frame.
    modifiers: Modifiers,
}

impl<T: Frame> Harness<T> {
    /// A harness around `app` with an initial frame painted, so the widget
    /// registry already names everything.
    pub fn new(app: T) -> Self {
        let mut harness = Self {
            ctx: egui::Context::default(),
            app,
            time: 0.0,
            last: None,
            modifiers: Modifiers::NONE,
        };
        harness.ctx.set_pixels_per_point(1.0);
        // egui paints an Area from the frame after it is first laid out, so a
        // harness that read the first frame would see no dockers at all.
        harness.frame();
        harness.frame();
        harness
    }

    /// Paints one frame with no events.
    pub fn frame(&mut self) {
        self.run(Vec::new());
    }

    /// Paints frames until `seconds` of input time pass: lets egui's
    /// double-click window expire between intentional clicks.
    pub fn wait(&mut self, seconds: f64) {
        let frames = (seconds * 60.0).ceil() as usize + 1;
        self.frames(frames);
    }

    /// Paints `frames` frames, for the camera transitions to settle.
    pub fn frames(&mut self, frames: usize) {
        for _ in 0..frames {
            self.frame();
        }
    }

    /// The last painted frame's output.
    pub fn last(&self) -> &FullOutput {
        self.last.as_ref().expect("a frame has been painted")
    }

    /// The rectangle of the widget named `id` in the last frame.
    pub fn rect(&self, id: &str) -> Rect {
        registry::rect_of(id)
            .unwrap_or_else(|| panic!("{id} must be painted; painted: {:?}", registry::ids()))
    }

    /// The centre of the widget named `id` in the last frame.
    pub fn center(&self, id: &str) -> Pos2 {
        self.rect(id).center()
    }

    /// Whether the last frame painted a widget named `id`.
    pub fn has(&self, id: &str) -> bool {
        registry::contains(id)
    }

    /// Every widget name painted in the last frame.
    pub fn ids(&self) -> Vec<String> {
        registry::ids()
    }

    /// Runs one frame with `events`, then paints a settling frame so widget
    /// state and hover use the new pointer position.
    pub fn run(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time),
            modifiers: self.modifiers,
            events,
            ..Default::default()
        };
        let ctx = self.ctx.clone();
        let app = &mut self.app;
        self.last = Some(ctx.run(input, |ctx| app.frame(ctx)));
    }

    /// Moves the pointer and presses `button` at `pos`.
    pub fn press_at(&mut self, pos: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.run(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button,
                pressed: true,
                modifiers,
            },
        ]);
    }

    /// Releases `button` at `pos`.
    pub fn release_at(&mut self, pos: Pos2, button: PointerButton, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.run(vec![Event::PointerButton {
            pos,
            button,
            pressed: false,
            modifiers,
        }]);
    }

    /// Clicks at `pos` with the left button.
    pub fn click_at(&mut self, pos: Pos2) {
        self.click_at_with(pos, Modifiers::NONE);
    }

    /// Right-clicks at `pos`: the press and release that open a context menu.
    pub fn right_click_at(&mut self, pos: Pos2) {
        self.run(vec![Event::PointerMoved(pos)]);
        self.press_at(pos, PointerButton::Secondary, Modifiers::NONE);
        self.release_at(pos, PointerButton::Secondary, Modifiers::NONE);
        self.run(vec![Event::PointerMoved(pos)]);
    }

    /// Right-clicks the centre of the widget named `id`.
    pub fn right_click(&mut self, id: &str) {
        let pos = self.center(id);
        self.right_click_at(pos);
    }

    /// Clicks at `pos` with the left button and `modifiers`.
    ///
    /// The pointer has to be seen over the widget on the frame before the
    /// press: egui resolves the interaction from the widgets registered by the
    /// previous frame, like a real pointer that has to arrive first.
    pub fn click_at_with(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.run(vec![Event::PointerMoved(pos)]);
        self.press_at(pos, PointerButton::Primary, modifiers);
        self.release_at(pos, PointerButton::Primary, modifiers);
        self.modifiers = Modifiers::NONE;
        self.run(vec![Event::PointerMoved(pos)]);
    }

    /// Clicks the centre of the widget named `id`.
    pub fn click(&mut self, id: &str) {
        let pos = self.center(id);
        self.click_at(pos);
    }

    /// Clicks the centre of the widget named `id` with `modifiers` held.
    pub fn click_with(&mut self, id: &str, modifiers: Modifiers) {
        let pos = self.center(id);
        self.click_at_with(pos, modifiers);
    }

    /// Double-clicks the centre of the widget named `id`.
    pub fn double_click(&mut self, id: &str) {
        let pos = self.center(id);
        self.click_at(pos);
        self.click_at(pos);
        self.frame();
    }

    /// Clicks a text field, then types `text` into it.
    pub fn type_into(&mut self, id: &str, text: &str) {
        self.click(id);
        self.run(vec![Event::Text(text.to_string())]);
        self.frame();
    }

    /// Replaces the text of a focused field: select-all and type.
    pub fn replace_text(&mut self, id: &str, text: &str) {
        self.click(id);
        self.run(vec![
            Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            },
            Event::Text(text.to_string()),
        ]);
        self.frame();
    }

    /// Sends one key press.
    pub fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.run(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
        self.modifiers = Modifiers::NONE;
        self.frame();
    }

    /// A wheel at `pos` with `delta` vertical scroll.
    pub fn wheel_at(&mut self, pos: Pos2, delta: f32) {
        self.run(vec![
            Event::PointerMoved(pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, delta),
                modifiers: Modifiers::NONE,
            },
        ]);
        self.frame();
    }

    /// Drags the left button from `from` to `to` over several frames, then
    /// releases at the final position.
    pub fn drag_from_to(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        self.run(vec![Event::PointerMoved(from)]);
        self.press_at(from, button, Modifiers::NONE);
        let steps = 6;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let pos = from + (to - from) * t;
            self.run(vec![Event::PointerMoved(pos)]);
        }
        self.release_at(to, button, Modifiers::NONE);
        self.frame();
    }

    /// Middle-drags from `from` to `to` and releases there.
    pub fn middle_drag(&mut self, from: Pos2, to: Pos2) {
        self.drag_from_to(from, to, PointerButton::Middle);
    }

    /// Presses at `from` and moves to `to` without releasing.
    pub fn press_move(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        self.run(vec![Event::PointerMoved(from)]);
        self.press_at(from, button, Modifiers::NONE);
        let steps = 6;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let pos = from + (to - from) * t;
            self.run(vec![Event::PointerMoved(pos)]);
        }
    }

    /// Every filled rectangle painted in the last frame, in paint order, with
    /// its colour: the geometry oracle for "the dockers paint over the scene".
    pub fn painted_rects(&self) -> Vec<(Rect, egui::Color32)> {
        let mut rects = Vec::new();
        for clipped in &self.last().shapes {
            collect_rects(&clipped.shape, &mut rects);
        }
        rects
    }
}

/// A concrete editor harness.
pub type EditorHarness = Harness<RootView>;

/// A concrete startup-screen harness.
pub type StartupHarness = Harness<StartupView>;

fn collect_rects(shape: &egui::Shape, out: &mut Vec<(Rect, egui::Color32)>) {
    match shape {
        egui::Shape::Rect(rect_shape) => {
            out.push((rect_shape.rect, rect_shape.fill));
        }
        egui::Shape::Vec(shapes) => {
            for shape in shapes {
                collect_rects(shape, out);
            }
        }
        _ => {}
    }
}
