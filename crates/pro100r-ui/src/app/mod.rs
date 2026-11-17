//! The application state: everything the editor's shell shows and edits.
//!
//! The state is the single authoritative field list of the editor. The
//! components read it; the actions in [`crate::app::shell`] mutate it; the
//! engine owns every document mutation and the undo history.

use std::collections::BTreeSet;

use egui::Pos2;
use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::GroupId;
use pro100r_core::scene::camera::Camera;
use pro100r_core::scene::ContactMode;
use pro100r_engine::Engine;

use crate::app::group_settings::GroupSettingsState;
use crate::app::property_manager::PanelSettingsState;

pub mod command_manager;
pub mod commands;
pub mod context_menu;
pub mod feature_manager;
pub mod files;
pub mod group_settings;
pub mod heads_up;
pub mod inspector;
pub mod menu_bar;
pub mod property_manager;
pub mod shell;
pub mod startup;
pub mod status_bar;
pub mod viewport;

pub use shell::RootView;
pub use startup::StartupView;

/// The CommandManager's active tab on the Design mode. The other modes have no
/// tabs of their own yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolbarTab {
    #[default]
    Model,
    View,
}

/// The Save As dialog's working state. The project is renamed only when the
/// user confirms a non-empty name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveAsState {
    /// The name being typed, prefilled with the current project name.
    pub name: String,
}

/// What a viewport context menu acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextTarget {
    /// The menu belongs to the panels that were selected when it opened. One
    /// entry means a single panel; several mean the whole selection, so the
    /// menu command acts on all of them at once.
    Panels(Vec<usize>),
    /// The menu belongs to empty viewport space: hidden panels can be restored.
    Empty,
}

/// An open viewport context menu, at the pointer position it was opened.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextMenu {
    pub pos: Pos2,
    pub target: ContextTarget,
}

/// The root view's state. The authoritative field list for the editor shell.
pub struct AppState {
    pub engine: Engine,
    pub camera: Camera,
    /// The primary selected panel; always the last entry of `multi_selected`.
    pub selected: Option<usize>,
    /// Every selected panel. A plain click replaces the list.
    pub multi_selected: Vec<usize>,
    /// True while the Add Panel command is armed. Cleared as soon as a panel
    /// is placed.
    pub arming_add_panel: bool,
    /// The PropertyManager's working copy. `Some` means the dialog is open.
    pub settings: Option<PanelSettingsState>,
    /// The GroupSettings dialog's working copy. `Some` means it is open.
    pub group_settings: Option<GroupSettingsState>,
    pub fullscreen: bool,
    pub status_message: Option<String>,
    /// The engine's conflict report, recomputed by `refresh_conflicts`.
    pub conflicts: EngineConflictReport,
    /// True while Shift is held. Drives the collision bypass during a pointer
    /// move or resize gesture. Keyboard nudges never bypass: there Shift
    /// scales their step (ADR-0007).
    pub shift_held: bool,
    /// The CommandManager's active tab.
    pub toolbar_tab: ToolbarTab,
    /// Scene setting: draw the selected panel's shadow. Presentation state
    /// only — not persisted, not undoable.
    pub show_shadows: bool,
    /// Which contact patches the viewport highlights. Presentation state only.
    pub contact_mode: ContactMode,
    /// Whether the FeatureManager design tree is docked on the left.
    pub show_feature_manager: bool,
    /// Whether the Inspector rail is docked on the right.
    pub show_inspector: bool,
    /// Panels temporarily hidden from the viewport. Presentation state only —
    /// not persisted and never part of the undo history. Hiding a panel keeps
    /// it in the document and in the design tree, where the eye column brings
    /// it back.
    pub hidden: BTreeSet<usize>,
    /// The groups whose FeatureManager rows are collapsed. Presentation state
    /// only — not persisted and never part of the undo history.
    pub collapsed_groups: BTreeSet<GroupId>,
    /// The FeatureManager's search filter. Presentation state only.
    pub feature_filter: String,
    /// The viewport context menu, if one is open.
    pub context_menu: Option<ContextMenu>,
    /// The index of the menu bar's open dropdown, if any.
    pub open_menu: Option<usize>,
    /// The Save As dialog's working state. `Some` means the dialog is open.
    pub save_as: Option<SaveAsState>,
    /// True while the Open dialog lists the saved projects.
    pub open_dialog: bool,
    /// Set by File > New: the startup screen takes over and shows the
    /// new-project form.
    pub new_project_requested: bool,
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

    /// Every selected panel, tolerating callers that only set `selected`.
    /// The primary panel is last.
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
