# Rewrite the UI tests on a headless egui harness

Status: resolved

`tests/support` runs the real frame function into an `egui::Context` and drives
it with `RawInput`: move → press → release across frames, wheel, drag, keys and
text. Tests address widgets by registry name. The ported state tests
(48), the acceptance suite (28), the startup and file tests cover the old
behaviour plus the new components.
