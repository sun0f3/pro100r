# Environment Findings — egui on this machine

Empirically verified on 2026-11-12, during the migration from GPUI to egui.
These are facts measured here, not guesses.

## Toolchain

- Rust 1.98.1 via `rust-toolchain.toml`. The workspace builds with
  `cargo build --offline` because the registry cache already holds the crates.
- Machine: Apple M1 Pro, Metal 3. eframe's wgpu renderer (Metal) works; glow
  remains available as a fallback, but `apps/pro100r` selects `Renderer::Wgpu`.
  The viewport is wgpu-only. The former painter path and its environment
  switch were removed in P5; headless UI tests still paint the background fill
  and do not execute the GPU callback.

## Toolkit

```toml
egui = "0.31"
eframe = "0.31"
```

- Only `apps/pro100r` depends on `eframe`; `pro100r-ui` depends on `egui` only,
  so the components can be driven by any `egui::Context` (headless tests do
  exactly that).
- `eframe::run_native` with `NativeOptions { viewport: ViewportBuilder::default()
  .with_inner_size([1280.0, 860.0]) }` opens the window. The app implements
  `eframe::App::update(&mut self, ctx, _frame)` and forwards to the UI.
- Cyrillic renders with the default fonts: the startup screen and the status
  messages are in Russian and showed correctly on screen.

## Facts that changed the design

- **An `egui::Area` paints from the frame after it is first laid out.** The
  dockers are painted inside one full-window `CentralPanel` (not as areas), so
  this only affects the menu dropdown and modals. A harness that reads the first
  frame sees no dialog; the test support module paints two frames before
  asserting.
- **egui's double-click detection is time-only.** Two releases within 0.3 s are
  a double-click regardless of position, and three within 0.6 s are a triple
  click. The viewport therefore keeps its own position-aware detection (8 px,
  350 ms); without it, two quick clicks on different panels opened the
  PropertyManager. Tests that click twice on purpose wait 0.8 s first, so the
  pair is not counted as a triple click.
- **Input state needs `RawInput.modifiers`.** Setting modifiers only on the
  pointer events is not enough: `ctx.input(|i| i.modifiers)` reads the per-frame
  state. The headless harness sets it before every frame.
- **Clicks need a hover frame first.** A pointer that moves and presses in the
  same frame is not yet over the widget: interaction is resolved from the
  rectangles registered by the previous frame. The harness always paints a
  pointer-move frame before the press.
- **The wheel must be gated by the dockers' rectangles.** The viewport owns the
  whole window; a scroll over a docker only avoids the scene because the shell
  passes the docker rectangles and the viewport ignores input inside them.

## Screenshots

`ViewportCommand::Screenshot` gives the exact window framebuffer:
`ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()))`,
then read `egui::Event::Screenshot { image, .. }` from `ctx.input` and save it.
`apps/pro100r/examples/editor_preview.rs` does this when `PRO100R_SHOT` is set
(it uses the `image` crate as a dev-dependency to encode the PNG). This is more
reliable than `screencapture`, which captures whatever window is on top and was
blocked by window-activation permissions on this machine.

## Headless testing

The acceptance suite runs the real frame function into an `egui::Context` with
`RawInput { screen_rect, time, modifiers, events }` and no window:

```rust
let input = RawInput {
    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
    time: Some(time),
    modifiers,
    events,
    ..Default::default()
};
ctx.run(input, |ctx| root.ui(ctx));
```

Widgets are addressed by the names they publish into
`pro100r_ui::ui_kit::registry`; `Harness::click("ribbon-tab-Dev")` finds the
rectangle, sends move → press → release across frames and asserts on the app
state. No GPU, no display, no external test framework.

## Previous toolkit

The GPUI notes are kept in the git history and in
`docs/research/2026-11-11-gpui-modal-hit-testing.md`. The pin needed
`gpui_platform`'s `runtime_shaders` feature because the Metal Toolchain is not
installable on this machine — one of the reasons for the migration (ADR-0009).
