//! Dockers: the named bars of the editor shell that hang over the Viewport.
//!
//! A Docker owns its frame — placement, height, background — while its
//! content owns the layout inside it. That split is what lets the shell add a
//! Docker (a Browser on the left, say) without copying absolute layout, and it
//! keeps the frame identical for every Docker.
//!
//! The scene is never clipped to the Viewport rectangle: the Dockers are
//! painted after the Viewport, so an opaque Docker hides the scene behind it.
//! See `docs/adr/0001-dockers-hang-over-the-viewport.md`.

use crate::scene::camera::ViewInsets;
use crate::theme::Tokens;
use gpui::{div, prelude::*, px, rgb, Div, IntoElement};

/// The edge of the Viewport a Docker hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
}

impl Edge {
    /// Pins the bar to its edge and gives it the Docker's surface: the
    /// Toolbar reads as part of the window frame, the Status line recedes
    /// behind the scene.
    fn hang(self, bar: Div) -> Div {
        let t = Tokens::get();
        match self {
            Edge::Top => bar.top_0().bg(rgb(t.panel)),
            Edge::Bottom => bar.bottom_0().bg(rgb(t.chrome)),
        }
    }
}

/// The insets the Dockers take from the Viewport, in logical pixels.
///
/// Fullscreen has no Dockers, so it takes nothing. The heights come from the
/// theme, which makes the free area a pure function of the window size — the
/// camera can fit before anything is laid out.
pub fn insets(fullscreen: bool) -> ViewInsets {
    if fullscreen {
        return ViewInsets::default();
    }
    let height = Tokens::get().docker_h as f64;
    ViewInsets {
        top: height,
        bottom: height,
        ..ViewInsets::default()
    }
}

/// Renders `content` as a floating Docker over the Viewport. The caller
/// chooses the corner with `top`/`left`; the frame — background, rounded
/// corners, pointer occlusion — is shared with the edge Dockers.
pub fn floating(content: impl IntoElement) -> Div {
    let t = Tokens::get();
    div()
        .absolute()
        .occlude()
        .bg(rgb(t.panel))
        .rounded_md()
        .p_2()
        .text_color(rgb(t.ink))
        .child(content)
}

/// Renders `content` as a Docker hanging from `edge`: full width, a fixed
/// height, and blocking the pointer from the Viewport beneath it.
pub fn render(edge: Edge, content: impl IntoElement) -> Div {
    let bar = div()
        .absolute()
        .left_0()
        .right_0()
        .h(px(Tokens::get().docker_h))
        .flex()
        .items_center()
        // A Docker takes the pointer over its own area: wheel and clicks must
        // not reach the scene behind it.
        .occlude();
    edge.hang(bar).child(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_takes_no_insets() {
        let insets = insets(true);
        assert_eq!(insets, ViewInsets::default());
    }

    #[test]
    fn the_dockers_take_their_height_from_the_theme() {
        let insets = insets(false);
        let height = Tokens::get().docker_h as f64;
        assert_eq!(insets.top, height);
        assert_eq!(insets.bottom, height);
        assert_eq!(insets.left, 0.0);
        assert_eq!(insets.right, 0.0);
    }
}
