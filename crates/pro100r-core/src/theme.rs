//! The one colour, spacing and typography contract for the whole app.
//!
//! UI code must not spell out colours: it reads them from [`Tokens`]. The
//! module is deliberately toolkit-free so `scene` can use the 3D palette too;
//! `Tokens` stores plain `0xRRGGBB`/`0xRRGGBBAA` integers and the front end
//! unpacks them into whatever colour type its toolkit uses.
//!
//! The app ships two themes, [`Theme::Dark`] (default) and [`Theme::Light`].
//! Both define the same semantic roles; a component that only works in one
//! theme is unfinished. The active theme is installed once per frame through
//! [`Theme::install`], which also sets [`Tokens`].

use std::cell::Cell;

use serde::{Deserialize, Serialize};

/// The application's colour theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    /// The theme's UI palette.
    pub fn tokens(self) -> Tokens {
        match self {
            Theme::Dark => Tokens::DARK,
            Theme::Light => Tokens::LIGHT,
        }
    }

    /// The theme's 3D scene palette.
    pub fn scene(self) -> SceneTokens {
        match self {
            Theme::Dark => SceneTokens::DARK,
            Theme::Light => SceneTokens::LIGHT,
        }
    }

    /// The theme currently installed on this thread.
    pub fn current() -> Theme {
        CURRENT_THEME.with(Cell::get)
    }

    /// Installs `self` for this thread: the theme and its palette.
    pub fn install(self) {
        Tokens::set(self.tokens());
        CURRENT_THEME.with(|current| current.set(self));
    }
}

/// The UI's colours and metrics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    // Surfaces and ink.
    pub bg: u32,
    /// The space around the Room in the Viewport: a dark void in the dark
    /// theme, pale paper in the light theme.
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
    /// The fill of a primary button, the only surface that carries white text.
    pub accent_deep: u32,
    /// The text colour on [`Tokens::accent_deep`].
    pub on_accent: u32,
    pub active: u32,
    pub highlight: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    pub border: u32,
    pub border_strong: u32,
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
    /// The height of the ribbon's tab strip inside [`Tokens::ribbon_h`].
    pub ribbon_tab_h: f32,
    /// The height of the status bar along the window's bottom edge.
    pub status_h: f32,
    /// The default width of the FeatureManager design tree on the left.
    pub feature_w: f32,
    /// The width of the Inspector rail on the right (design target; the
    /// PropertyManager is still a modal).
    pub inspector_w: f32,
    /// The height of a Docker's row of controls.
    pub docker_h: f32,
    /// The width of the mode block at the ribbon's left edge.
    pub mode_block_w: f32,
    /// The width of the mode switcher's dropdown.
    pub mode_menu_w: f32,
}

impl Tokens {
    /// The default dark palette.
    pub const DARK: Tokens = Tokens {
        bg: 0x0c0f14,
        space: 0x11151f,
        panel: 0x12161f,
        raised: 0x1e2638,
        surface: 0x181e2b,
        field: 0x0c0f14,
        chrome: 0x0c0f14,
        overlay: 0x000000a6,
        ink: 0xe2e8f0,
        ink_dim: 0xcbd5e1,
        ink_muted: 0x8290ab,
        accent: 0x0ea5e9,
        accent_soft: 0x0d3751,
        accent_deep: 0x0369a1,
        on_accent: 0xffffff,
        active: 0x273147,
        highlight: 0x7dd3fc,
        success: 0x34d399,
        warning: 0xfbbf24,
        danger: 0xfb7185,
        border: 0x2a344a,
        border_strong: 0x37435f,
        lock: 0xd6a35c,
        space_1: 4.0,
        space_2: 8.0,
        space_3: 12.0,
        space_4: 16.0,
        space_6: 24.0,
        radius_sm: 4.0,
        radius_md: 6.0,
        radius_lg: 8.0,
        font_micro: 9.0,
        font_small: 10.0,
        font_body: 12.0,
        font_label: 11.0,
        font_title: 14.0,
        control_h: 26.0,
        app_bar_h: 40.0,
        ribbon_h: 96.0,
        ribbon_tab_h: 28.0,
        status_h: 24.0,
        feature_w: 288.0,
        inspector_w: 320.0,
        docker_h: 32.0,
        mode_block_w: 148.0,
        mode_menu_w: 420.0,
    };

    /// The light palette: the same roles on paper.
    pub const LIGHT: Tokens = Tokens {
        bg: 0xe9edf3,
        space: 0xf1f4f8,
        panel: 0xf6f7f9,
        raised: 0xeceff4,
        surface: 0xffffff,
        field: 0xffffff,
        chrome: 0xe4e9f0,
        overlay: 0x0b12204d,
        ink: 0x1a2233,
        ink_dim: 0x3f4a5e,
        ink_muted: 0x5b6b84,
        accent: 0x0284c7,
        accent_soft: 0xe0f2fe,
        accent_deep: 0x0369a1,
        on_accent: 0xffffff,
        active: 0xdde4ee,
        highlight: 0x0369a1,
        success: 0x047857,
        warning: 0xb45309,
        danger: 0xbe123c,
        border: 0xd5dce7,
        border_strong: 0xb9c4d4,
        lock: 0x92400e,
        space_1: 4.0,
        space_2: 8.0,
        space_3: 12.0,
        space_4: 16.0,
        space_6: 24.0,
        radius_sm: 4.0,
        radius_md: 6.0,
        radius_lg: 8.0,
        font_micro: 9.0,
        font_small: 10.0,
        font_body: 12.0,
        font_label: 11.0,
        font_title: 14.0,
        control_h: 26.0,
        app_bar_h: 40.0,
        ribbon_h: 96.0,
        ribbon_tab_h: 28.0,
        status_h: 24.0,
        feature_w: 288.0,
        inspector_w: 320.0,
        docker_h: 32.0,
        mode_block_w: 148.0,
        mode_menu_w: 420.0,
    };

    /// The active palette. A thread-local (as in SolidCraft) keeps the
    /// signature of every widget free of theme plumbing; a later light theme
    /// changes it once per frame.
    pub fn get() -> Tokens {
        CURRENT.with(|current| current.get())
    }

    /// Installs a palette for this thread. Prefer [`Theme::install`], which
    /// keeps the theme and the palette in step.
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
    static CURRENT_THEME: Cell<Theme> = const { Cell::new(Theme::Dark) };
}

/// Colours of the 3D scene for one theme, as RGBA in 0..1.
///
/// The `.p100` document and the renderer do not own colours: the front end
/// picks this palette from [`Theme`] and hands it to the scene builder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneTokens {
    pub room: [f32; 4],
    pub grid: [f32; 4],
    pub edge: [f32; 4],
    pub selection: [f32; 4],
    pub selection_edge: [f32; 4],
    pub hover: [f32; 4],
    pub group_edge: [f32; 4],
    pub group_edge_hover: [f32; 4],
    pub conflict: [f32; 4],
    pub conflict_volume: [f32; 4],
    pub contact: [f32; 4],
    pub contact_rim: [f32; 4],
    pub axis_x: [f32; 4],
    pub axis_y: [f32; 4],
    pub axis_z: [f32; 4],
    pub dimension: [f32; 4],
    pub dimension_text: [f32; 4],
    pub shadow: [f32; 4],
    pub handle_fill: [f32; 4],
    pub handle_edge: [f32; 4],
}

impl SceneTokens {
    /// The dark scene: a technical grid in a dark void.
    pub const DARK: SceneTokens = SceneTokens {
        room: [0.090, 0.114, 0.161, 1.0],
        grid: [0.165, 0.204, 0.290, 0.45],
        edge: [0.043, 0.059, 0.078, 1.0],
        selection: [0.055, 0.647, 0.914, 0.30],
        selection_edge: [0.220, 0.741, 0.973, 1.0],
        hover: [0.490, 0.827, 0.988, 1.0],
        group_edge: [0.008, 0.518, 0.780, 1.0],
        group_edge_hover: [0.220, 0.741, 0.973, 0.75],
        conflict: [0.957, 0.247, 0.369, 1.0],
        conflict_volume: [0.957, 0.247, 0.369, 0.35],
        contact: [0.063, 0.725, 0.506, 0.35],
        contact_rim: [0.016, 0.471, 0.341, 1.0],
        axis_x: [0.937, 0.267, 0.267, 1.0],
        axis_y: [0.133, 0.773, 0.369, 1.0],
        axis_z: [0.220, 0.741, 0.973, 1.0],
        dimension: [0.133, 0.827, 0.933, 1.0],
        dimension_text: [0.404, 0.910, 0.976, 1.0],
        shadow: [0.0, 0.0, 0.0, 0.55],
        handle_fill: [1.0, 1.0, 1.0, 1.0],
        handle_edge: [0.220, 0.741, 0.973, 1.0],
    };

    /// The light scene: the same grid on paper-white room surfaces.
    pub const LIGHT: SceneTokens = SceneTokens {
        room: [1.0, 1.0, 1.0, 1.0],
        grid: [0.765, 0.800, 0.859, 0.80],
        edge: [0.227, 0.173, 0.110, 1.0],
        selection: [0.008, 0.518, 0.780, 0.22],
        selection_edge: [0.008, 0.518, 0.780, 1.0],
        hover: [0.055, 0.647, 0.914, 1.0],
        group_edge: [0.012, 0.412, 0.631, 1.0],
        group_edge_hover: [0.055, 0.647, 0.914, 0.75],
        conflict: [0.882, 0.114, 0.282, 1.0],
        conflict_volume: [0.882, 0.114, 0.282, 0.30],
        contact: [0.063, 0.725, 0.506, 0.35],
        contact_rim: [0.016, 0.471, 0.341, 1.0],
        axis_x: [0.863, 0.149, 0.149, 1.0],
        axis_y: [0.086, 0.639, 0.290, 1.0],
        axis_z: [0.008, 0.518, 0.780, 1.0],
        dimension: [0.012, 0.412, 0.631, 1.0],
        dimension_text: [0.027, 0.349, 0.522, 1.0],
        shadow: [0.0, 0.0, 0.0, 0.18],
        handle_fill: [1.0, 1.0, 1.0, 1.0],
        handle_edge: [0.008, 0.518, 0.780, 1.0],
    };
}

/// The panel colours the settings modal offers.
pub const MATERIAL_SWATCHES: [u32; 5] = [0xc2a382, 0x9a6a4a, 0xe8e0d0, 0x505a66, 0x883333];

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(hex: u32) -> f32 {
        fn channel(value: u32) -> f32 {
            let value = value as f32 / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel((hex >> 16) & 0xff)
            + 0.7152 * channel((hex >> 8) & 0xff)
            + 0.0722 * channel(hex & 0xff)
    }

    fn contrast(a: u32, b: u32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn both_themes_define_their_palette() {
        for tokens in [Tokens::DARK, Tokens::LIGHT] {
            for colour in [
                tokens.bg,
                tokens.space,
                tokens.panel,
                tokens.raised,
                tokens.surface,
                tokens.field,
                tokens.chrome,
                tokens.ink,
                tokens.ink_dim,
                tokens.ink_muted,
                tokens.accent,
                tokens.accent_soft,
                tokens.accent_deep,
                tokens.on_accent,
                tokens.active,
                tokens.highlight,
                tokens.success,
                tokens.warning,
                tokens.danger,
                tokens.border,
                tokens.border_strong,
                tokens.lock,
            ] {
                assert_ne!(colour, 0, "every palette colour must be defined");
            }
        }
        assert_ne!(Tokens::DARK, Tokens::LIGHT);
    }

    #[test]
    fn both_themes_meet_the_contrast_floor() {
        for tokens in [Tokens::DARK, Tokens::LIGHT] {
            assert!(
                contrast(tokens.ink, tokens.panel) >= 4.5,
                "primary text must pass AA"
            );
            assert!(
                contrast(tokens.ink_dim, tokens.panel) >= 4.5,
                "secondary text must pass AA"
            );
            assert!(
                contrast(tokens.ink_muted, tokens.panel) >= 4.5,
                "muted text must pass AA"
            );
            assert!(
                contrast(tokens.on_accent, tokens.accent_deep) >= 4.5,
                "primary buttons must pass AA"
            );
        }
    }

    #[test]
    fn theme_serializes_as_a_lowercase_name() {
        assert_eq!(serde_json::to_string(&Theme::Dark).unwrap(), "\"dark\"");
        assert_eq!(serde_json::to_string(&Theme::Light).unwrap(), "\"light\"");
        assert_eq!(
            serde_json::from_str::<Theme>("\"light\"").unwrap(),
            Theme::Light
        );
    }

    #[test]
    fn installing_a_theme_sets_its_palette() {
        Theme::install(Theme::Light);
        assert_eq!(Theme::current(), Theme::Light);
        assert_eq!(Tokens::get(), Tokens::LIGHT);
        assert_eq!(Theme::Light.scene(), SceneTokens::LIGHT);
        assert_ne!(SceneTokens::DARK, SceneTokens::LIGHT);
        Theme::install(Theme::Dark);
        assert_eq!(Tokens::get(), Tokens::DARK);
    }
}
