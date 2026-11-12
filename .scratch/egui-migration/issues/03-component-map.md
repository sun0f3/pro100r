# Split the shell into the workbench components

Status: resolved

`app/shell.rs` keeps `AppState`, the actions and the layout (`Chrome`), and
composes `menu_bar`, `command_manager`, `feature_manager`, `heads_up`,
`viewport`, `status_bar`, `property_manager`, `files` and `startup`. The scene
paints the whole window and the dockers paint after it (ADR-0001); the
FeatureManager and the heads-up card are new components in the map.
