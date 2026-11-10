pub mod docker;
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
    /// during a move or resize. This is a **field**, not a method.
    pub shift_held: bool,
    /// Every selected panel. The primary selection is `selected` and is
    /// always the last entry here; a plain click replaces the list.
    pub multi_selected: Vec<usize>,
    /// The Toolbar's active tab.
    pub toolbar_tab: ToolbarTab,
    /// Scene setting: draw the selected panel's shadow on the visible room
    /// surfaces. Presentation state only — not persisted, not undoable.
    pub show_shadows: bool,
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
