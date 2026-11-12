pub mod docker;
pub mod files;
pub mod modal;
pub mod root;
pub mod settings;
pub mod startup;
pub mod status_line;
pub mod toolbar;
pub mod viewport;

pub use root::RootView;
pub use settings::PanelSettingsState;
pub use startup::StartupView;

/// The Toolbar's active tab. Dev holds developer-only scene settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarTab {
    #[default]
    Main,
    Dev,
}

/// The Save As dialog's working state. The project is renamed only when the
/// user confirms a non-empty name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveAsState {
    /// The name being typed, prefilled with the current project name.
    pub name: String,
    /// True until the first typed character: typing replaces the prefilled
    /// name instead of appending to it.
    pub replace_on_type: bool,
}

/// A request from the editor to the shell that owns it, for actions that
/// replace the editor rather than mutate it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellRequest {
    /// Show the startup screen's new-project form.
    NewProject,
}

use crate::engine::collision::EngineConflictReport;
use crate::engine::Engine;
use crate::scene::camera::Camera;

/// The root view's state. The authoritative field list for the editor shell.
pub struct AppState {
    pub engine: Engine,
    pub camera: Camera,
    pub selected: Option<usize>,
    /// True while the Add Panel button is armed. Set by the toolbar
    /// button; cleared as soon as a panel is placed.
    pub arming_add_panel: bool,
    /// The panel settings modal's working copy. `Some` means the modal
    /// is open. There is no separate `settings_open` flag.
    pub settings: Option<PanelSettingsState>,
    pub fullscreen: bool,
    pub status_message: Option<String>,
    /// The engine's conflict report, recomputed by `refresh_conflicts`.
    /// The computation is engine-owned; the app layer keeps a copy for
    /// rendering.
    pub conflicts: EngineConflictReport,
    /// True while the Shift key is held. Drives the collision bypass
    /// during a pointer move or resize gesture. Keyboard nudges never
    /// bypass: there Shift scales their step (ADR-0007). This is a
    /// **field**, not a method.
    pub shift_held: bool,
    /// Every selected panel. The primary selection is `selected` and is
    /// always the last entry here; a plain click replaces the list.
    pub multi_selected: Vec<usize>,
    /// The Toolbar's active tab.
    pub toolbar_tab: ToolbarTab,
    /// Scene setting: draw the selected panel's shadow on the visible room
    /// surfaces. Presentation state only — not persisted, not undoable.
    pub show_shadows: bool,
    /// True while the File menu's dropdown is open.
    pub file_menu_open: bool,
    /// The Save As dialog's working state. `Some` means the dialog is open.
    pub save_as: Option<SaveAsState>,
    /// True while the Open dialog lists the saved projects.
    pub open_dialog: bool,
}

impl AppState {
    /// Selects exactly `index`, replacing any multi-selection.
    pub fn select_only(&mut self, index: usize) {
        self.selected = Some(index);
        self.multi_selected = vec![index];
    }

    /// Clears every selected panel.
    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.multi_selected.clear();
    }

    /// Adds `index` to the selection, or removes it when already selected.
    /// The last clicked panel stays primary; removing the primary falls back
    /// to the previous last entry.
    pub fn toggle_selection(&mut self, index: usize) {
        if let Some(position) = self.multi_selected.iter().position(|i| *i == index) {
            self.multi_selected.remove(position);
            self.selected = self.multi_selected.last().copied();
        } else {
            self.multi_selected.push(index);
            self.selected = Some(index);
        }
    }

    /// Every selected panel, tolerating callers that only set `selected`
    /// (older tests and command paths). The primary panel is last.
    pub fn selected_indices(&self) -> Vec<usize> {
        let mut indices = self.multi_selected.clone();
        if let Some(primary) = self.selected {
            if !indices.contains(&primary) {
                indices.push(primary);
            }
        }
        indices
    }

    pub fn selection_count(&self) -> usize {
        self.selected_indices().len()
    }
}
