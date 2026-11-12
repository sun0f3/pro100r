# Build the ui_kit: surfaces, named widgets and the registry

Status: resolved

`ui_kit::Surface` decides fill, border, radius and padding; `frame::area`
draws a docker at an exact rectangle inside the shell's single full-window UI;
`frame::dialog` wraps `egui::Modal`; `frame::popup` draws a drop-down.
`widgets` contains the only button/text-field/menu-row/swatch constructors and
publishes each rectangle into `ui_kit::registry` under a stable name.
