use crate::document::Panel;

/// The panel settings modal's editable copy. The panel in the document is
/// untouched until the user confirms; the modal UI and the apply/editability
/// helpers arrive with the settings task.
pub struct PanelSettingsState {
    /// The working copy the user edits.
    pub panel: Panel,
}

impl PanelSettingsState {
    /// A working copy of the panel's current state.
    pub fn from_panel(panel: &Panel) -> Self {
        Self { panel: panel.clone() }
    }
}
