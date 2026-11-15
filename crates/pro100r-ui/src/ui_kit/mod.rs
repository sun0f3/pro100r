//! The one place that owns window chrome.
//!
//! Every docked bar, floating card, dialog and menu is drawn through this
//! module: background, border, corner radius, padding and spacing come from
//! the theme, never from a component. A component returns its content; the kit
//! decides how the surface looks. That split is what lets the shell add a new
//! Docker without copying absolute layout, and what keeps the palette in one
//! place.
//!
//! Widgets publish their painted rectangle into [`registry`] under a stable
//! name, so tests (and future automation) address components by name rather
//! than by pixels.

pub mod frame;
pub mod menu;
pub mod registry;
pub mod style;
pub mod widgets;

use egui::Color32;
use pro100r_core::theme::Tokens;

/// The semantic purpose of a surface.
///
/// A surface says *what* an area is for, not where it goes: the application
/// bar is the window's top row, a panel is a docked card, a dialog is a modal
/// card. Placement is the shell's business.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// The menu bar along the window's top edge.
    ApplicationBar,
    /// The CommandManager's ribbon under the application bar.
    Ribbon,
    /// A docked card: the FeatureManager design tree.
    Panel,
    /// The bar along the window's bottom edge.
    Chrome,
    /// A card floating over the scene.
    Floating,
    /// A modal card.
    Dialog,
    /// A drop-down menu.
    Popup,
    /// A transient message card.
    Toast,
}

impl Surface {
    /// The surface's background.
    pub fn fill(self) -> Color32 {
        let t = Tokens::get();
        match self {
            Surface::ApplicationBar | Surface::Ribbon | Surface::Panel => rgb(t.panel),
            Surface::Floating => rgb(t.surface),
            Surface::Chrome => rgb(t.chrome),
            Surface::Dialog | Surface::Popup => rgb(t.surface),
            Surface::Toast => rgb(t.raised),
        }
    }

    /// The border colour, when the surface has one.
    pub fn border(self) -> Option<Color32> {
        match self {
            Surface::Panel | Surface::Floating | Surface::Dialog | Surface::Popup => {
                Some(rgb(Tokens::get().border))
            }
            _ => None,
        }
    }

    /// The corner radius in pixels.
    pub fn radius(self) -> f32 {
        let t = Tokens::get();
        match self {
            Surface::ApplicationBar | Surface::Ribbon | Surface::Chrome => 0.0,
            Surface::Panel => t.radius_sm,
            Surface::Floating | Surface::Dialog | Surface::Popup | Surface::Toast => t.radius_md,
        }
    }

    /// The inner padding in pixels.
    pub fn margin(self) -> f32 {
        let t = Tokens::get();
        match self {
            Surface::ApplicationBar | Surface::Ribbon | Surface::Chrome => t.space_1,
            Surface::Panel | Surface::Floating | Surface::Toast => t.space_2,
            Surface::Dialog => t.space_4,
            Surface::Popup => t.space_1,
        }
    }
}

/// Unpacks a `0xRRGGBB` theme token into a colour.
pub fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

/// Unpacks a `0xRRGGBBAA` theme token into a colour.
pub fn rgba(hex: u32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        ((hex >> 24) & 0xff) as u8,
        ((hex >> 16) & 0xff) as u8,
        ((hex >> 8) & 0xff) as u8,
        (hex & 0xff) as u8,
    )
}

/// The body text colour.
pub fn ink() -> Color32 {
    rgb(Tokens::get().ink)
}

/// The secondary text colour.
pub fn ink_dim() -> Color32 {
    rgb(Tokens::get().ink_dim)
}

/// The disabled and hint text colour.
pub fn ink_muted() -> Color32 {
    rgb(Tokens::get().ink_muted)
}

/// The accent colour: primary buttons, selections.
pub fn accent() -> Color32 {
    rgb(Tokens::get().accent)
}

/// The warning colour: rejected actions, conflicts.
pub fn warning() -> Color32 {
    rgb(Tokens::get().warning)
}

/// The highlight colour: the active toggle, the armed placement.
pub fn highlight() -> Color32 {
    rgb(Tokens::get().highlight)
}

/// The border colour.
pub fn border() -> Color32 {
    rgb(Tokens::get().border)
}
