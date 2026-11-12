# Environment Findings — GPUI on this machine

Verified empirically on 2026-11-06. These are facts, not guesses; each was tested.

## Toolchain

- Default `rustc` is **1.94.0** — **too old**. `gpui-pre` 0.3.11 uses `std::hint::cold_path`,
  still unstable in 1.94 → `error[E0658]: use of unstable library feature 'cold_path'`.
- **Rust 1.98.1** is installed (`rustup toolchain list` → `1.98.1-aarch64-apple-darwin`).
  Use it via a `rust-toolchain.toml` pinning `channel = "1.98.1"`. `cold_path` compiles fine there.
- Machine: Apple M1 Pro, Metal 3, `MTLCreateSystemDefaultDevice()` returns "Apple M1 Pro".

## GPUI crate selection

There is no plain `gpui` crate on crates.io worth using (0.1.0/0.2.x are ancient/yanked).
The maintained repackaging is:

```toml
gpui = { package = "gpui-pre", version = "0.3.11" }
```

`gpui-pre` 0.3.11 is a snapshot of Zed's GPUI with `gpui-macros`, `gpui-platform`,
`gpui-apple`/`gpui-macos`, `gpui-wgpu` split into sibling crates.

## Metal Toolchain problem and the fix

`gpui-pre-apple`'s build script compiles `src/shaders.metal` with Apple's `metal` compiler.
On this machine:

```
error: cannot execute tool 'metal' due to missing Metal Toolchain;
use: xcodebuild -downloadComponent MetalToolchain
```

The Metal Toolchain component is **not installed** and cannot be installed:
`xcodebuild -downloadComponent MetalToolchain` fails with "Failed fetching catalog",
and the direct `.pkg` download redirects to an Apple Developer login (HTTP 302 → idmsa).

**Fix:** enable the `runtime_shaders` feature. The build script then emits a stitched
`.metal` source file instead of invoking `metal`, and the renderer compiles the shaders
at runtime via `MTLDevice::newLibraryWithSource`. No Metal Toolchain needed.

This requires enabling `runtime_shaders` on the **platform** crate, which forwards it to
`gpui_macos`/`gpui_ios`:

```toml
gpui_platform = { package = "gpui-pre-platform", version = "0.3.11", default-features = false, features = ["runtime_shaders"] }
```

Verified: builds clean, window opens, content renders (a red background with a green
child square was visually confirmed on screen).

## wgpu is not an option on macOS in this crate family

`gpui-pre-wgpu` is a real, cross-platform wgpu renderer (wgpu 30, works over Metal/Vulkan/
GL, has `WgpuHeadlessRenderer` and `new_from_surface`). But `gpui-pre-platform` only wires
it in for Linux:

```toml
[target.'cfg(target_os = "linux")'.dependencies.gpui_wgpu]
```

On macOS the platform crate depends on `gpui-pre-macos` (Metal). So enabling wgpu on macOS
would mean replacing the windowing layer too, not just swapping the renderer. Not worth it:
Metal already works via `runtime_shaders`.

## API notes for this GPUI version

- `Application::new()` is not the entry point; use `gpui_platform::application().run(|cx| ...)`.
- `cx.open_window(WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), .. }, |_w, cx| cx.new(|_| Root))`
  — the root-view closure takes `(&mut Window, &mut App)` and returns an `Entity<V>`.
  `WindowOptions` has `window_bounds`, **not** `bounds`.
- `Render::render(&mut self, window: &mut Window, cx: &mut Context<Self>)`.
- Style helpers: `size_full()` (not `size_ful()`), `px()`, `rgb()`, `div()`, `prelude::*`.

## Headless testing works

`TestAppContext` (needs `test-support` feature) provides GPUI visual tests with no display:

```rust
#[gpui::test]
fn renders_probe() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| Root);   // closure returns V, not Entity<V>
    let quads = cx.update(|window, _app| window.painted_quads());
    assert!(!quads.is_empty());
}
```

`VisualTestContext::update(|&mut Window, &mut App| ..)` gives access to
`window.painted_quads()` and `window.render_to_image()` (both `test-support` only).
Verified: 2 quads painted for a background + child div.

This matters for the MVP: the spec says GPUI/3D interaction is verified by manual
acceptance and excludes headless GPUI tests because "their rendering is not reliable
enough". That is true for pixel-perfect snapshot comparison of a 3D scene, but
**structural** assertions (does the toolbar exist, does clicking Add Panel arm it,
does the status line show the conflict count) are reliable here and should be automated.

## Capturing screenshots

`screencapture` returns blank images for GPU-composited GPUI windows — the window is real
and rendering (confirmed visually), but `screencapture -x -R <rect>` does not capture it.
Do not treat a blank `screencapture` result as a rendering failure. Use
`window.render_to_image()` in-process instead, or ask the user to look at the screen.

## Working Cargo.toml

```toml
[dependencies]
gpui = { package = "gpui-pre", version = "0.3.11", default-features = false, features = ["font-kit", "test-support"] }
gpui_platform = { package = "gpui-pre-platform", version = "0.3.11", default-features = false, features = ["runtime_shaders"] }
```

Add `rust-toolchain.toml` with `channel = "1.98.1"`.
