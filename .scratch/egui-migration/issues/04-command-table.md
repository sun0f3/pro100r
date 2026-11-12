# Make commands data

Status: resolved

`app/commands.rs` declares every command once: stable id, label, shortcut,
group, enabled predicate, checked state and the action. The Menu bar
(`menus`) and the CommandManager (`RIBBON`) render from it, and the keyboard map
dispatches `CommandId`s, so a command has one definition and four entry points.
