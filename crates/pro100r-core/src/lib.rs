//! The pro100r domain: geometry, document, GPU scene data and project files.
//!
//! Nothing here knows a UI toolkit. The crate is the bottom of the workspace:
//! it depends on `serde` only, and the `xtask` layer check enforces that.

pub mod collision;
pub mod cutting;
pub mod decor;
pub mod document;
pub mod geometry;
pub mod io;
pub mod report;
pub mod scene;
pub mod theme;
