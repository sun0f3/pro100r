//! The wgpu renderer for pro100r.
//!
//! P1 draws `pro100r_core::scene::render::RenderScene` — room surfaces, panel
//! instances, depth-tested edges and translucent decals — into an offscreen
//! colour/depth target with reversed depth and MSAA, then blits it into egui's
//! pass. `pro100r-ui` builds the scene and owns the callback glue's state.

mod callback;
mod renderer;

pub use callback::{install, installed, ViewportCallback};
pub use egui_wgpu;
pub use renderer::Renderer;
