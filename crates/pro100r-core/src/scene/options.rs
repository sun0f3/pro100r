//! Presentation options for the viewport. They never enter the document or
//! the undo history.

use crate::document::View;
use crate::scene::contact::ContactMode;

/// What the scene should show beyond the document itself.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneOptions {
    /// Which standard view is active. Decides the room surfaces on screen.
    pub view: View,
    /// Every selected panel. The last entry is the primary selection, which
    /// owns the resize handles.
    pub selection: Vec<usize>,
    /// The panel under the pointer.
    pub hover: Option<usize>,
    /// Draw the selected panel's footprint on the visible room surfaces.
    /// Only effective in Perspective.
    pub shadows: bool,
    /// The future X-ray mode: show hidden faces and edges too. Off by default.
    pub xray: bool,
    /// Which contact patches to highlight. Selected by default.
    pub contacts: ContactMode,
}

impl SceneOptions {
    /// Options for a view with nothing selected and every presentation
    /// feature off.
    pub fn new(view: View) -> Self {
        Self {
            view,
            selection: Vec::new(),
            hover: None,
            shadows: false,
            xray: false,
            contacts: ContactMode::Selected,
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selection.contains(&index)
    }
}
