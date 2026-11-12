//! Menus are data.
//!
//! A menu bar is a list of [`Menu`]s, each a list of [`Entry`]s. The entries
//! carry the command id, its label, shortcut, enabled and checked state; the
//! renderer knows nothing about the application and returns the id that was
//! clicked. The shell dispatches it.

use egui::{Pos2, Rect, Ui};

use super::{frame, registry, widgets};

/// One command row of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The command id the row dispatches.
    pub id: String,
    pub label: String,
    /// The shortcut hint shown on the right; empty when the command has none.
    pub shortcut: String,
    pub enabled: bool,
    pub checked: bool,
}

impl Item {
    /// A row that dispatches `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            shortcut: String::new(),
            enabled: true,
            checked: false,
        }
    }

    pub fn shortcut(mut self, shortcut: &str) -> Self {
        self.shortcut = shortcut.to_string();
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

/// A row of a menu: a command or a separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Item(Item),
    Separator,
}

/// One menu of the bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub label: &'static str,
    pub entries: Vec<Entry>,
}

impl Menu {
    /// An empty menu with `label` on the bar.
    pub fn new(label: &'static str) -> Self {
        Self {
            label,
            entries: Vec::new(),
        }
    }

    pub fn item(mut self, item: Item) -> Self {
        self.entries.push(Entry::Item(item));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }
}

/// What the bar did this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The command id the user picked, if any.
    pub clicked: Option<String>,
    /// The menu that should be open next frame.
    pub open: Option<usize>,
}

/// The width of a drop-down card.
const DROPDOWN_WIDTH: f32 = 240.0;

/// Draws the menu bar in `rect` and, when `open` is set, that menu's dropdown.
///
/// Returns the picked command id (if any) and the index of the menu that
/// should stay open. The caller dispatches the id and decides when to close.
pub fn bar(ui: &mut Ui, rect: Rect, menus: &[Menu], open: Option<usize>, title: &str) -> Outcome {
    let mut clicked = None;
    let mut next_open = open;
    frame::area(ui, "app-bar", rect, super::Surface::ApplicationBar, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = pro100r_core::theme::Tokens::get().space_1;
            for (index, menu) in menus.iter().enumerate() {
                let id = format!("menubar-{}", menu.label);
                let active = next_open == Some(index);
                let response = widgets::button(ui, &id, menu.label, true, active);
                if response.clicked() {
                    next_open = if active { None } else { Some(index) };
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::muted(ui, title);
            });
        });
    });
    if let Some(index) = next_open {
        if let Some(menu) = menus.get(index) {
            if let Some(anchor) = registry::rect_of(&format!("menubar-{}", menu.label)) {
                let pos = Pos2::new(anchor.left(), anchor.bottom());
                frame::popup(ui, "menu-dropdown", pos, DROPDOWN_WIDTH, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for entry in &menu.entries {
                        match entry {
                            Entry::Separator => widgets::menu_separator(ui),
                            Entry::Item(item) => {
                                let id = format!("menu-{}", item.id);
                                let response = widgets::menu_row(
                                    ui,
                                    &id,
                                    &item.label,
                                    &item.shortcut,
                                    item.enabled,
                                    item.checked,
                                );
                                if response.clicked() && item.enabled {
                                    clicked = Some(item.id.clone());
                                }
                            }
                        }
                    }
                });
            }
        }
    }
    Outcome {
        clicked,
        open: next_open,
    }
}
