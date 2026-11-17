//! The command table: every user action is data.
//!
//! A command has an id, a label, an optional shortcut, an enabled predicate
//! over the app state and an action. The menu bar, the CommandManager ribbon
//! and the keyboard map all read this table, so a command added here appears
//! everywhere at once and no component owns a private list of buttons.
//!
//! The table lives in the UI on purpose: many commands are interactive
//! (arming a placement, opening a dialog, animating the camera) and do not
//! belong in the domain. The engine still owns every document mutation, and
//! the UI reaches it only through `RootView`'s actions.

use crate::app::shell::RootView;
use crate::app::AppState;
use pro100r_core::document::View;
use pro100r_core::scene::ContactMode;
use pro100r_core::theme::Theme;
use pro100r_engine::movement::MoveDirection;

/// A user action, identified by a stable string in menus and the registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CommandId {
    FileNew,
    FileOpen,
    FileSave,
    FileSaveAs,
    EditUndo,
    EditRedo,
    EditDelete,
    GroupPanels,
    UngroupPanels,
    PanelAdd,
    PanelExtend,
    MoveForward,
    MoveBackward,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
    ViewPerspective,
    ViewFront,
    ViewRear,
    ViewTop,
    ViewBottom,
    ViewFit,
    CollisionToggle,
    ShadowsToggle,
    ContactsSelected,
    ContactsAll,
    ContactsOff,
    FeatureManagerToggle,
    InspectorToggle,
    Fullscreen,
    ThemeDark,
    ThemeLight,
}

/// The ribbon/menu grouping of a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    File,
    Edit,
    Panels,
    Move,
    View,
    Collisions,
    Display,
    Contacts,
}

impl CommandId {
    /// Whether the command changes the panels or the history. The List and
    /// Cutting screens show the project, so these commands only run on the
    /// Design mode.
    pub fn edits_document(self) -> bool {
        matches!(
            self,
            CommandId::EditUndo
                | CommandId::EditRedo
                | CommandId::EditDelete
                | CommandId::GroupPanels
                | CommandId::UngroupPanels
                | CommandId::PanelAdd
                | CommandId::PanelExtend
                | CommandId::MoveForward
                | CommandId::MoveBackward
                | CommandId::MoveLeft
                | CommandId::MoveRight
                | CommandId::MoveUp
                | CommandId::MoveDown
        )
    }

    /// Every command, in menu order.
    pub const ALL: &'static [CommandId] = &[
        CommandId::FileNew,
        CommandId::FileOpen,
        CommandId::FileSave,
        CommandId::FileSaveAs,
        CommandId::EditUndo,
        CommandId::EditRedo,
        CommandId::EditDelete,
        CommandId::GroupPanels,
        CommandId::UngroupPanels,
        CommandId::PanelAdd,
        CommandId::PanelExtend,
        CommandId::MoveForward,
        CommandId::MoveBackward,
        CommandId::MoveLeft,
        CommandId::MoveRight,
        CommandId::MoveUp,
        CommandId::MoveDown,
        CommandId::ViewPerspective,
        CommandId::ViewFront,
        CommandId::ViewRear,
        CommandId::ViewTop,
        CommandId::ViewBottom,
        CommandId::ViewFit,
        CommandId::CollisionToggle,
        CommandId::ShadowsToggle,
        CommandId::ContactsSelected,
        CommandId::ContactsAll,
        CommandId::ContactsOff,
        CommandId::FeatureManagerToggle,
        CommandId::InspectorToggle,
        CommandId::Fullscreen,
        CommandId::ThemeDark,
        CommandId::ThemeLight,
    ];

    /// The stable id: used by the menu items, the ribbon widgets and tests.
    pub fn id(self) -> &'static str {
        match self {
            CommandId::FileNew => "file.new",
            CommandId::FileOpen => "file.open",
            CommandId::FileSave => "file.save",
            CommandId::FileSaveAs => "file.save-as",
            CommandId::EditUndo => "edit.undo",
            CommandId::EditRedo => "edit.redo",
            CommandId::EditDelete => "edit.delete",
            CommandId::GroupPanels => "edit.group",
            CommandId::UngroupPanels => "edit.ungroup",
            CommandId::PanelAdd => "panel.add",
            CommandId::PanelExtend => "panel.extend",
            CommandId::MoveForward => "panel.move-forward",
            CommandId::MoveBackward => "panel.move-backward",
            CommandId::MoveLeft => "panel.move-left",
            CommandId::MoveRight => "panel.move-right",
            CommandId::MoveUp => "panel.move-up",
            CommandId::MoveDown => "panel.move-down",
            CommandId::ViewPerspective => "view.perspective",
            CommandId::ViewFront => "view.front",
            CommandId::ViewRear => "view.rear",
            CommandId::ViewTop => "view.top",
            CommandId::ViewBottom => "view.bottom",
            CommandId::ViewFit => "view.fit",
            CommandId::CollisionToggle => "collision.toggle",
            CommandId::ShadowsToggle => "display.shadows",
            CommandId::ContactsSelected => "display.contacts.selected",
            CommandId::ContactsAll => "display.contacts.all",
            CommandId::ContactsOff => "display.contacts.off",
            CommandId::FeatureManagerToggle => "view.feature-manager",
            CommandId::InspectorToggle => "view.inspector",
            CommandId::Fullscreen => "window.fullscreen",
            CommandId::ThemeDark => "view.theme.dark",
            CommandId::ThemeLight => "view.theme.light",
        }
    }

    /// The menu/ribbon label.
    pub fn label(self) -> &'static str {
        match self {
            CommandId::FileNew => "New",
            CommandId::FileOpen => "Open…",
            CommandId::FileSave => "Save",
            CommandId::FileSaveAs => "Save As…",
            CommandId::EditUndo => "Undo",
            CommandId::EditRedo => "Redo",
            CommandId::EditDelete => "Delete Panel",
            CommandId::GroupPanels => "Group Panels",
            CommandId::UngroupPanels => "Ungroup Panels",
            CommandId::PanelAdd => "Add Panel",
            CommandId::PanelExtend => "Extend Panel",
            CommandId::MoveForward => "Forward",
            CommandId::MoveBackward => "Back",
            CommandId::MoveLeft => "Left",
            CommandId::MoveRight => "Right",
            CommandId::MoveUp => "Up",
            CommandId::MoveDown => "Down",
            CommandId::ViewPerspective => "Perspective",
            CommandId::ViewFront => "Front",
            CommandId::ViewRear => "Rear",
            CommandId::ViewTop => "Top",
            CommandId::ViewBottom => "Bottom",
            CommandId::ViewFit => "Fit Room",
            CommandId::CollisionToggle => "Collision Mode",
            CommandId::ShadowsToggle => "Shadows",
            CommandId::ContactsSelected => "Contacts: Selected",
            CommandId::ContactsAll => "Contacts: All",
            CommandId::ContactsOff => "Contacts: Off",
            CommandId::FeatureManagerToggle => "FeatureManager",
            CommandId::InspectorToggle => "Inspector",
            CommandId::Fullscreen => "Fullscreen",
            CommandId::ThemeDark => "Dark Theme",
            CommandId::ThemeLight => "Light Theme",
        }
    }

    /// The default shortcut, for the menu hint and the keyboard map.
    pub fn shortcut(self) -> Option<&'static str> {
        match self {
            CommandId::FileNew => Some("⌘N"),
            CommandId::FileOpen => Some("⌘O"),
            CommandId::FileSave => Some("⌘S"),
            CommandId::FileSaveAs => Some("⇧⌘S"),
            CommandId::EditUndo => Some("⌘Z"),
            CommandId::EditRedo => Some("⇧⌘Z"),
            CommandId::EditDelete => Some("⌫"),
            CommandId::GroupPanels => Some("⌘G"),
            CommandId::UngroupPanels => Some("⇧⌘G"),
            CommandId::PanelExtend => Some("R"),
            CommandId::CollisionToggle => Some("I"),
            CommandId::Fullscreen => Some("F11"),
            _ => None,
        }
    }

    /// The command's group, for the ribbon.
    pub fn group(self) -> Group {
        match self {
            CommandId::FileNew
            | CommandId::FileOpen
            | CommandId::FileSave
            | CommandId::FileSaveAs => Group::File,
            CommandId::EditUndo
            | CommandId::EditRedo
            | CommandId::EditDelete
            | CommandId::GroupPanels
            | CommandId::UngroupPanels => Group::Edit,
            CommandId::PanelAdd | CommandId::PanelExtend => Group::Panels,
            CommandId::MoveForward
            | CommandId::MoveBackward
            | CommandId::MoveLeft
            | CommandId::MoveRight
            | CommandId::MoveUp
            | CommandId::MoveDown => Group::Move,
            CommandId::ViewPerspective
            | CommandId::ViewFront
            | CommandId::ViewRear
            | CommandId::ViewTop
            | CommandId::ViewBottom
            | CommandId::ViewFit
            | CommandId::FeatureManagerToggle
            | CommandId::InspectorToggle
            | CommandId::ThemeDark
            | CommandId::ThemeLight => Group::View,
            CommandId::CollisionToggle => Group::Collisions,
            CommandId::ShadowsToggle | CommandId::Fullscreen => Group::Display,
            CommandId::ContactsSelected | CommandId::ContactsAll | CommandId::ContactsOff => {
                Group::Contacts
            }
        }
    }
}

/// Whether a command can run in `state`. A disabled command stays visible and
/// explains itself through the menu's greyed row.
pub fn enabled(command: CommandId, state: &AppState) -> bool {
    if command.edits_document() && state.mode != crate::app::Mode::Design {
        return false;
    }
    match command {
        CommandId::EditUndo => state.engine.can_undo(),
        CommandId::EditRedo => state.engine.can_redo(),
        CommandId::GroupPanels => state.selection_count() >= 2,
        CommandId::UngroupPanels => state.selected_indices().iter().any(|index| {
            state
                .engine
                .panel(*index)
                .is_some_and(|panel| panel.group.is_some())
        }),
        CommandId::EditDelete
        | CommandId::PanelExtend
        | CommandId::MoveForward
        | CommandId::MoveBackward
        | CommandId::MoveLeft
        | CommandId::MoveRight
        | CommandId::MoveUp
        | CommandId::MoveDown => state.selected.is_some(),
        _ => true,
    }
}

/// Whether a toggle command's state is currently on.
pub fn checked(command: CommandId, state: &AppState) -> bool {
    match command {
        CommandId::CollisionToggle => {
            state.engine.collision_mode() == pro100r_core::document::CollisionMode::Advanced
        }
        CommandId::ShadowsToggle => state.show_shadows,
        CommandId::ContactsSelected => state.contact_mode == ContactMode::Selected,
        CommandId::ContactsAll => state.contact_mode == ContactMode::All,
        CommandId::ContactsOff => state.contact_mode == ContactMode::Off,
        CommandId::FeatureManagerToggle => state.show_feature_manager,
        CommandId::InspectorToggle => state.show_inspector,
        CommandId::Fullscreen => state.fullscreen,
        CommandId::ThemeDark => Theme::current() == Theme::Dark,
        CommandId::ThemeLight => Theme::current() == Theme::Light,
        CommandId::ViewPerspective => state.engine.view() == View::Perspective,
        CommandId::ViewFront => state.engine.view() == View::Front,
        CommandId::ViewRear => state.engine.view() == View::Rear,
        CommandId::ViewTop => state.engine.view() == View::Top,
        CommandId::ViewBottom => state.engine.view() == View::Bottom,
        CommandId::PanelAdd => state.arming_add_panel,
        _ => false,
    }
}

/// Runs a command through the editor's actions.
pub fn run(command: CommandId, root: &mut RootView) -> bool {
    if !enabled(command, &root.state) {
        // A command the mode disables does nothing when it is reached through
        // a stale menu or a shortcut, instead of editing behind the screen.
        return false;
    }
    match command {
        CommandId::FileNew => root.request_new(),
        CommandId::FileOpen => root.begin_open(),
        CommandId::FileSave => {
            let _ = root.save();
        }
        CommandId::FileSaveAs => root.begin_save_as(),
        CommandId::EditUndo => root.undo(),
        CommandId::EditRedo => root.redo(),
        CommandId::EditDelete => root.delete_selected(),
        CommandId::GroupPanels => {
            root.group_selected();
        }
        CommandId::UngroupPanels => {
            root.ungroup_selected();
        }
        CommandId::PanelAdd => root.toggle_add_panel(),
        CommandId::PanelExtend => root.extend_selected(),
        CommandId::MoveForward => root.move_selected(MoveDirection::Forward),
        CommandId::MoveBackward => root.move_selected(MoveDirection::Backward),
        CommandId::MoveLeft => root.move_selected(MoveDirection::Left),
        CommandId::MoveRight => root.move_selected(MoveDirection::Right),
        CommandId::MoveUp => root.move_selected(MoveDirection::Up),
        CommandId::MoveDown => root.move_selected(MoveDirection::Down),
        CommandId::ViewPerspective => root.set_view(View::Perspective),
        CommandId::ViewFront => root.set_view(View::Front),
        CommandId::ViewRear => root.set_view(View::Rear),
        CommandId::ViewTop => root.set_view(View::Top),
        CommandId::ViewBottom => root.set_view(View::Bottom),
        CommandId::ViewFit => root.fit_room(),
        CommandId::CollisionToggle => root.toggle_collision_mode(),
        CommandId::ShadowsToggle => root.toggle_shadows(),
        CommandId::ContactsSelected => root.state.contact_mode = ContactMode::Selected,
        CommandId::ContactsAll => root.state.contact_mode = ContactMode::All,
        CommandId::ContactsOff => root.state.contact_mode = ContactMode::Off,
        CommandId::FeatureManagerToggle => root.toggle_feature_manager(),
        CommandId::InspectorToggle => root.toggle_inspector(),
        CommandId::Fullscreen => root.toggle_fullscreen(),
        CommandId::ThemeDark => root.set_theme(Theme::Dark),
        CommandId::ThemeLight => root.set_theme(Theme::Light),
    }
    true
}

/// Finds a command by its stable id.
pub fn find(id: &str) -> Option<CommandId> {
    CommandId::ALL.iter().copied().find(|c| c.id() == id)
}

/// A ribbon group: commands shown side by side under one caption.
pub struct RibbonGroup {
    pub label: &'static str,
    pub commands: &'static [CommandId],
}

/// A ribbon tab of the CommandManager.
pub struct RibbonTab {
    pub label: &'static str,
    pub tab: crate::app::ToolbarTab,
    pub groups: &'static [RibbonGroup],
}

/// The CommandManager's static layout. Commands are ids; their labels,
/// enabled state and action come from this table.
pub const RIBBON: &[RibbonTab] = &[
    RibbonTab {
        label: "Model",
        tab: crate::app::ToolbarTab::Model,
        groups: &[
            RibbonGroup {
                label: "Panels",
                commands: &[CommandId::PanelAdd, CommandId::PanelExtend],
            },
            RibbonGroup {
                label: "Edit",
                commands: &[
                    CommandId::EditDelete,
                    CommandId::GroupPanels,
                    CommandId::UngroupPanels,
                    CommandId::EditUndo,
                    CommandId::EditRedo,
                ],
            },
            RibbonGroup {
                label: "Move",
                commands: &[
                    CommandId::MoveForward,
                    CommandId::MoveBackward,
                    CommandId::MoveLeft,
                    CommandId::MoveRight,
                    CommandId::MoveUp,
                    CommandId::MoveDown,
                ],
            },
            RibbonGroup {
                label: "Collisions",
                commands: &[CommandId::CollisionToggle],
            },
        ],
    },
    RibbonTab {
        label: "View",
        tab: crate::app::ToolbarTab::View,
        groups: &[
            RibbonGroup {
                label: "View",
                commands: &[
                    CommandId::ViewPerspective,
                    CommandId::ViewFront,
                    CommandId::ViewRear,
                    CommandId::ViewTop,
                    CommandId::ViewBottom,
                    CommandId::ViewFit,
                ],
            },
            RibbonGroup {
                label: "Display",
                commands: &[
                    CommandId::ShadowsToggle,
                    CommandId::FeatureManagerToggle,
                    CommandId::InspectorToggle,
                ],
            },
            RibbonGroup {
                label: "Contacts",
                commands: &[
                    CommandId::ContactsSelected,
                    CommandId::ContactsAll,
                    CommandId::ContactsOff,
                ],
            },
            RibbonGroup {
                label: "Appearance",
                commands: &[
                    CommandId::ThemeDark,
                    CommandId::ThemeLight,
                    CommandId::Fullscreen,
                ],
            },
        ],
    },
];

/// The ribbon tabs of `mode`. Only Design has tabs so far; the other modes
/// keep the switcher and leave the band empty rather than invent commands.
pub fn ribbon(mode: crate::app::Mode) -> &'static [RibbonTab] {
    match mode {
        crate::app::Mode::Design => RIBBON,
        crate::app::Mode::List | crate::app::Mode::Cutting => &[],
    }
}

/// The menu bar's menus, built from the command table.
pub fn menus(state: &AppState) -> Vec<ui_kit_menu::Menu> {
    use ui_kit_menu::Item;
    let item = |command: CommandId| {
        let mut row = Item::new(command.id(), command.label())
            .enabled(enabled(command, state))
            .checked(checked(command, state));
        if let Some(shortcut) = command.shortcut() {
            row = row.shortcut(shortcut);
        }
        row
    };
    vec![
        ui_kit_menu::Menu::new("File")
            .item(item(CommandId::FileNew))
            .item(item(CommandId::FileOpen))
            .separator()
            .item(item(CommandId::FileSave))
            .item(item(CommandId::FileSaveAs)),
        ui_kit_menu::Menu::new("Edit")
            .item(item(CommandId::EditUndo))
            .item(item(CommandId::EditRedo))
            .separator()
            .item(item(CommandId::EditDelete))
            .item(item(CommandId::PanelExtend))
            .separator()
            .item(item(CommandId::GroupPanels))
            .item(item(CommandId::UngroupPanels)),
        ui_kit_menu::Menu::new("View")
            .item(item(CommandId::ViewPerspective))
            .item(item(CommandId::ViewFront))
            .item(item(CommandId::ViewRear))
            .item(item(CommandId::ViewTop))
            .item(item(CommandId::ViewBottom))
            .separator()
            .item(item(CommandId::ViewFit))
            .item(item(CommandId::FeatureManagerToggle))
            .item(item(CommandId::InspectorToggle))
            .separator()
            .item(item(CommandId::ShadowsToggle))
            .item(item(CommandId::ContactsSelected))
            .item(item(CommandId::ContactsAll))
            .item(item(CommandId::ContactsOff))
            .separator()
            .item(item(CommandId::ThemeDark))
            .item(item(CommandId::ThemeLight))
            .separator()
            .item(item(CommandId::Fullscreen)),
        ui_kit_menu::Menu::new("Insert").item(item(CommandId::PanelAdd)),
    ]
}

use crate::ui_kit::menu as ui_kit_menu;
