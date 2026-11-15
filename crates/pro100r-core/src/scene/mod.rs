pub mod camera;
pub mod contact;
pub mod geometry;
pub mod matrix;
pub mod options;
pub mod pick;
pub mod render;

pub use camera::VIEWPORT;
pub use contact::{ContactMode, ContactPatch, CONTACT_TOLERANCE};
pub use matrix::Mat4;
pub use options::SceneOptions;
pub use pick::ActiveSurface;
pub use render::RenderScene;

/// The room grid spacing, in millimetres. The status bar reports it and the
/// scene draws the grid at this step.
pub const GRID_STEP_MM: f64 = 500.0;
