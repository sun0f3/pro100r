# Project files: save, save as, new, open

## Goal

A project is a room plus its panels and the session context (view, collision
mode). It is persisted as a versioned JSON file, and the application must let
the user create a new project, open a saved one, save, and save under a new
name — both at startup and from the editor's top menubar.

## Requirements

- The saved JSON contains the project name, the room (width, depth, height),
  every panel (position, dimensions, orientation, material, colour, name,
  dimension locks), the current view, and the collision mode.
- The file carries a `schema_version`. Unknown versions are rejected with a
  readable error, never silently misread.
- At startup the user chooses **Создать новый проект** or **Открыть проект**.
  Creating collects the room dimensions; opening lists the saved projects.
- The top menubar has a **File** menu with the dropdown items **Save**,
  **Save As**, **New**, **Open** (English labels as requested).
- **Save** writes to the file the project was opened from or last saved to;
  with no such file yet it writes to the project's default path.
- **Save As** asks for a name, renames the project, and writes a new file.
- **Open** lists the saved project files and loads the chosen one in place.
- **New** returns to the startup screen's new-project form.
- Keyboard: Cmd+S saves, Shift+Cmd+S is Save As, Cmd+N is New, Cmd+O is Open.
  Escape closes the menu and any open dialog.
- Failures are reported in the status line; the application keeps running.
- Loading a project starts with an empty undo history.

## Decisions

- The storage directory stays the app's user-data `projects` directory
  (`PRO100R_DATA_DIR` overrides it for tests); there is no native file picker
  in this GPUI snapshot, so the Open dialog lists that directory.
- One file per project name: saving under an existing name overwrites it.
- The choice of storage format is plain JSON with a schema version (the
  existing `io::schema` format); "JSON 5" in the request is read as the JSON
  format, not the JSON5 dialect.
- Project renaming is session metadata, not an undoable panel edit.

## Out of scope

- Deleting or moving project files, a recents history beyond the storage
  directory, unsaved-changes confirmation, autosave/recovery.
