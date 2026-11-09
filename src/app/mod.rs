pub mod root;
pub mod settings;
pub mod startup;
pub mod status_line;
pub mod toolbar;
pub mod viewport;

pub use root::RootView;
pub use settings::PanelSettingsState;
pub use startup::StartupView;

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
}
