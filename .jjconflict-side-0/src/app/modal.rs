//! Shared chrome for full-window modal dialogs.
//!
//! GPUI has no modal primitive. An overlay paints on top of the scene but,
//! unless its hitbox opts in, it does not own the pointer: hit testing walks
//! every hitbox at the pointer and dispatches the event to all of them, so a
//! full-window Viewport underneath would keep selecting panels while the
//! user clicked a dialog field. `occlude()` installs
//! `HitboxBehavior::BlockMouse`, which makes hit testing stop at this
//! backdrop: every hitbox behind it is treated as not hovered, and mouse
//! events — including scroll — never reach it.
//!
//! Every full-window modal must be built on [`backdrop`]. Do not hand-roll an
//! absolutely positioned full-window overlay: forgetting `occlude()` makes
//! the modal silently click-through, and paint order does not save it.

use crate::theme::Tokens;
use gpui::{div, prelude::*, rgba, Div, Styled};

/// The dimmed, pointer-owning layer shared by every modal. The dialog card
/// and its controls are children, painted after this hitbox, so they stay
/// interactive while everything behind the backdrop does not.
pub fn backdrop() -> Div {
    let t = Tokens::get();
    div()
        .debug_selector(|| "modal-backdrop".to_string())
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .occlude()
        .bg(rgba(t.overlay))
        .flex()
        .items_center()
        .justify_center()
}
