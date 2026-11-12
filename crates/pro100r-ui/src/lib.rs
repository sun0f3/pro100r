//! The egui front end for pro100r.
//!
//! This crate is a leaf of the workspace graph: it depends on the domain and
//! the engine, and nothing depends on it except the application binary. The UI
//! never owns design data — it reads `AppState` and acts through the engine.
//!
//! The window is a composition of components, in the order a CAD workbench
//! stacks them: the menu bar, the command ribbon, the design tree, the
//! heads-up view card, the scene, and the status bar. [`ui_kit`] owns all
//! chrome; [`app`] owns the state and the component boundaries.

pub mod app;
pub mod ui_kit;
