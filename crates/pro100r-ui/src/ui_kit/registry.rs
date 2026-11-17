//! The widget registry: every named widget publishes its painted rectangle
//! each frame.
//!
//! Tests address components **by name**, not by pixel: they look up
//! `ribbon-tab-View` and click its centre. The registry also makes "which
//! widgets exist" assertable — a dialog that grows a dimension stepper shows
//! up as a new name, and a test can reject it.
//!
//! Names are the ones the components pass to the widget helpers; they are a
//! stable contract, not debug output.

use egui::{Pos2, Rect};
use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    /// The widgets painted in the frame currently being built.
    static RECTS: RefCell<BTreeMap<String, Rect>> = const { RefCell::new(BTreeMap::new()) };
}

/// Starts a frame: a widget that is not painted this frame stops resolving.
pub fn begin_frame() {
    RECTS.with(|rects| rects.borrow_mut().clear());
}

/// Records the painted rectangle of the widget named `id`.
pub fn publish(id: impl Into<String>, rect: Rect) {
    RECTS.with(|rects| {
        rects.borrow_mut().insert(id.into(), rect);
    });
}

/// The rectangle of the widget named `id`, in the last painted frame.
pub fn rect_of(id: &str) -> Option<Rect> {
    RECTS.with(|rects| rects.borrow().get(id).copied())
}

/// The centre of the widget named `id`, in the last painted frame.
pub fn center_of(id: &str) -> Option<Pos2> {
    rect_of(id).map(|rect| rect.center())
}

/// Every name painted in the last frame, sorted.
pub fn ids() -> Vec<String> {
    RECTS.with(|rects| rects.borrow().keys().cloned().collect())
}

/// Whether the last frame painted a widget named `id`.
pub fn contains(id: &str) -> bool {
    RECTS.with(|rects| rects.borrow().contains_key(id))
}
