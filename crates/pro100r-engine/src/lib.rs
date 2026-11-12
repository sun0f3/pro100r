//! The editing engine: the undo history, collision-aware movement and the
//! panel commands. It owns every document mutation and depends on the domain
//! only — no UI toolkit, no window.

pub mod command;
#[allow(clippy::module_inception)]
pub mod engine;
pub mod movement;

pub use command::{Command, EditKind, History};
pub use engine::Engine;
