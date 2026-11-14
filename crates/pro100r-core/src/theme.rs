//! The one colour, spacing and typography contract for the whole app.
//!
//! UI code must not spell out colours: it reads them from [`Tokens`]. The
//! module is deliberately toolkit-free so `scene` can use the 3D palette too;
//! `Tokens` stores plain `0xRRGGBB`/`0xRRGGBBAA` integers and the front end
//! unpacks them into whatever colour type its toolkit uses.

use std::cell::Cell;

/// The UI's colours and metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    // Surfaces and ink.
    pub bg: u32,
    /// The space around the Room in the Viewport. White, matching the Room's
    /// surfaces, so the Room reads as a lit model rather than a lit box in a
    /// dark void.
    pub space: u32,
    pub panel: u32,
    pub raised: u32,
    pub surface: u32,
    pub field: u32,
    pub chrome: u32,
    pub overlay: u32,
    pub ink: u32,
    pub ink_dim: u32,
    pub ink_muted: u32,

    // Accents and states.
    pub accent: u32,
    pub accent_soft: u32,
    pub active: u32,
    pub highlight: u32,
    pub warning: u32,
    pub border: u32,
    pub lock: u32,

    // Metrics, in logical pixels.
    pub space_1: f32,
    pub space_2: f32,
    pub space_3: f32,
    pub space_4: f32,
    pub space_6: f32,
    pub radius_sm: f32,
    pub radius_md: f32,
    pub radius_lg: f32,
    pub font_micro: f32,
    pub font_small: f32,
    pub font_body: f32,
    pub font_label: f32,
    pub font_title: f32,
    pub control_h: f32,
    /// The height of the application bar — the menu bar, the window's top row.
    pub app_bar_h: f32,
    /// The height of the CommandManager's ribbon: tabs, groups, buttons.
    pub ribbon_h: f32,
    /// The height of the status bar along the window's bottom edge.
    pub status_h: f32,
    /// The default width of the FeatureManager design tree on the left.
    pub feature_w: f32,
    /// The height of a Docker's row of controls.
    pub docker_h: f32,
}

impl Tokens {
    /// The dark palette the app ships with.
    pub const DARK: Tokens = Tokens {
        bg: 0x101014,
        space: 0xffffff,
        panel: 0x1e2228,
        raised: 0x2a2f38,
        surface: 0x23272e,
        field: 0x2f353d,
        chrome: 0x16181d,
        overlay: 0x00000099,
        ink: 0xd8dde2,
        ink_dim: 0xb0b8c0,
        ink_muted: 0x6a727c,
        accent: 0x4a6da8,
        accent_soft: 0x3a4048,
        active: 0x3d4450,
        highlight: 0xffd75f,
        warning: 0xff9050,
        border: 0x3a4048,
        lock: 0x6a5533,
        space_1: 4.0,
        space_2: 8.0,
        space_3: 12.0,
        space_4: 16.0,
        space_6: 24.0,
        radius_sm: 4.0,
        radius_md: 6.0,
        radius_lg: 8.0,
        font_micro: 10.0,
        font_small: 12.0,
        font_body: 14.0,
        font_label: 13.0,
        font_title: 20.0,
        control_h: 28.0,
        app_bar_h: 26.0,
        ribbon_h: 84.0,
        status_h: 26.0,
        feature_w: 208.0,
        docker_h: 36.0,
    };

    /// The active palette. A thread-local (as in SolidCraft) keeps the
    /// signature of every widget free of theme plumbing; a later light theme
    /// changes it once per frame.
    pub fn get() -> Tokens {
        CURRENT.with(|current| current.get())
    }

    /// Installs a palette for this thread.
    pub fn set(tokens: Tokens) {
        CURRENT.with(|current| current.set(tokens));
    }
}

impl Default for Tokens {
    fn default() -> Self {
        Self::DARK
    }
}

thread_local! {
    static CURRENT: Cell<Tokens> = const { Cell::new(Tokens::DARK) };
}

/// Colours of the 3D scene, as RGBA in 0..1 (the representation the scene
/// description and the front end share).
pub mod scene {
    /// The selected panel's faces: blue, 30 % opaque, so the material and the
    /// room still read through the highlight.
    pub const SELECTION: [f32; 4] = [0.20, 0.52, 1.0, 0.30];
    /// The selected panel's visible edges: bold black.
    pub const SELECTION_EDGE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    pub const HOVER: [f32; 4] = [0.55, 0.85, 1.0, 1.0];
    /// The group box around a selected group: a blue frame distinct from the
    /// black selection edges and the red conflict edges.
    pub const GROUP_EDGE: [f32; 4] = [0.10, 0.35, 0.95, 1.0];
    /// The group box while one of its panels is hovered but not selected.
    pub const GROUP_EDGE_HOVER: [f32; 4] = [0.35, 0.65, 1.0, 0.75];
    pub const CONFLICT: [f32; 4] = [1.0, 0.1, 0.1, 1.0];
    pub const CONFLICT_VOLUME: [f32; 4] = [1.0, 0.15, 0.15, 0.35];
    pub const EDGE: [f32; 4] = [0.15, 0.12, 0.08, 1.0];
    pub const GRID: [f32; 4] = [0.6, 0.6, 0.6, 0.5];
    /// The square corner resize handles: white fill, black outline.
    pub const HANDLE_FILL: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    /// The selected panel's shadow, projected onto a visible room surface.
    pub const SHADOW: [f32; 4] = [0.0, 0.0, 0.0, 0.22];
    pub const HANDLE_EDGE: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    pub const ROOM: [f32; 4] = [0.93, 0.93, 0.9, 1.0];
    /// The contact patch fill and its rim; green, distinct from the blue
    /// selection and the red conflict.
    pub const CONTACT: [f32; 4] = [0.10, 0.80, 0.40, 0.35];
    pub const CONTACT_RIM: [f32; 4] = [0.02, 0.50, 0.22, 1.0];
    pub const AXIS_X: [f32; 4] = [0.85, 0.25, 0.25, 1.0];
    pub const AXIS_Y: [f32; 4] = [0.20, 0.65, 0.30, 1.0];
    pub const AXIS_Z: [f32; 4] = [0.25, 0.45, 0.95, 1.0];
}

/// The panel colours the settings modal offers.
pub const MATERIAL_SWATCHES: [u32; 5] = [0xd2b48c, 0x9a6a4a, 0xe8e0d0, 0x505a66, 0x883333];
