use crate::app::root::RootView;
use crate::document::Material;
use crate::document::Panel;
use crate::theme::Tokens;
use gpui::{
    div, prelude::*, rgb, rgba, ClickEvent, Context, Div, Stateful, StatefulInteractiveElement,
    Styled,
};

/// A field the settings dialog can focus for keyboard entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsField {
    Length,
    Width,
    Thickness,
    Name,
}

/// The panel settings modal's editable copy. The panel in the document is
/// untouched until the user confirms.
pub struct PanelSettingsState {
    /// The working copy the user edits.
    pub panel: Panel,
    /// The field that receives typed characters, if any.
    pub focus: Option<SettingsField>,
    /// The raw text in the focused field. Numeric fields parse it into the
    /// working panel on every valid keystroke.
    pub buffer: String,
    /// True until the first typed character after focusing a numeric field:
    /// typing replaces the old value instead of appending to it.
    replace_on_type: bool,
}

impl PanelSettingsState {
    /// A working copy of the panel's current state.
    pub fn from_panel(panel: &Panel) -> Self {
        Self {
            panel: panel.clone(),
            focus: None,
            buffer: String::new(),
            replace_on_type: false,
        }
    }

    /// The edited panel, or `None` when any dimension is invalid
    /// (non-positive) or the focused field holds text that is not a positive
    /// number. This is the single validation point: the confirm action
    /// applies the result and does nothing when this is `None`. Locked
    /// dimensions are not editable in the modal, so their values pass
    /// through unchanged.
    pub fn apply(&self) -> Option<Panel> {
        if let Some(field) = self.focus {
            if field != SettingsField::Name && self.parsed_buffer().is_none() {
                return None;
            }
        }
        let panel = self.panel.clone();
        if panel.length <= 0.0 || panel.width <= 0.0 || panel.thickness <= 0.0 {
            return None;
        }
        Some(panel)
    }

    /// Whether `field` can be edited: numeric fields require their dimension
    /// lock to be off; the name is always editable.
    pub fn editable(&self, field: SettingsField) -> bool {
        match field {
            SettingsField::Length => !self.panel.locks.length,
            SettingsField::Width => !self.panel.locks.width,
            SettingsField::Thickness => !self.panel.locks.thickness,
            SettingsField::Name => true,
        }
    }

    /// Focus `field` and initialise its buffer. Returns false when the field
    /// is locked, in which case the focus does not move.
    pub fn focus_field(&mut self, field: SettingsField) -> bool {
        if !self.editable(field) {
            return false;
        }
        self.focus = Some(field);
        match field {
            SettingsField::Name => {
                self.buffer = self.panel.name.clone().unwrap_or_default();
                self.replace_on_type = false;
            }
            _ => {
                self.buffer = format!("{:.0}", self.field_value(field));
                self.replace_on_type = true;
            }
        }
        true
    }

    /// Leaves the focused field. An invalid numeric buffer keeps the focus,
    /// so the dialog cannot be confirmed with an empty or zero dimension.
    pub fn commit_field(&mut self) -> bool {
        match self.focus {
            None => true,
            Some(SettingsField::Name) => {
                self.focus = None;
                self.buffer.clear();
                true
            }
            Some(_) => {
                if self.parsed_buffer().is_some() {
                    self.focus = None;
                    self.buffer.clear();
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Drops the focus without validating, used when another control takes
    /// over (a step button, a lock, the material selector).
    pub fn clear_focus(&mut self) {
        self.focus = None;
        self.buffer.clear();
        self.replace_on_type = false;
    }

    /// Applies one typed character to the focused field.
    pub fn type_char(&mut self, ch: char) {
        let Some(field) = self.focus else {
            return;
        };
        if field == SettingsField::Name {
            self.buffer.push(ch);
            self.apply_name_buffer();
            return;
        }
        if !(ch.is_ascii_digit() || ch == '.' || ch == ',') {
            return;
        }
        if self.replace_on_type {
            self.buffer.clear();
            self.replace_on_type = false;
        }
        self.buffer.push(if ch == ',' { '.' } else { ch });
        if let Some(value) = self.parsed_buffer() {
            self.set_field_value(field, value);
        }
    }

    /// Deletes the last character of the focused field.
    pub fn backspace(&mut self) {
        let Some(field) = self.focus else {
            return;
        };
        self.replace_on_type = false;
        self.buffer.pop();
        if field == SettingsField::Name {
            self.apply_name_buffer();
        } else if let Some(value) = self.parsed_buffer() {
            self.set_field_value(field, value);
        }
    }

    /// The text shown in the value cell of `field`.
    pub fn display(&self, field: SettingsField) -> String {
        if self.focus == Some(field) {
            return if self.buffer.is_empty() {
                "_".to_string()
            } else {
                self.buffer.clone()
            };
        }
        match field {
            SettingsField::Length => format!("{:.0} mm", self.panel.length),
            SettingsField::Width => format!("{:.0} mm", self.panel.width),
            SettingsField::Thickness => format!("{:.0} mm", self.panel.thickness),
            SettingsField::Name => self
                .panel
                .name
                .clone()
                .unwrap_or_else(|| "(no name)".to_string()),
        }
    }

    /// The current numeric value of `field`.
    fn field_value(&self, field: SettingsField) -> f64 {
        match field {
            SettingsField::Length => self.panel.length,
            SettingsField::Width => self.panel.width,
            SettingsField::Thickness => self.panel.thickness,
            SettingsField::Name => 0.0,
        }
    }

    fn set_field_value(&mut self, field: SettingsField, value: f64) {
        if !(value.is_finite() && value > 0.0) {
            return;
        }
        match field {
            SettingsField::Length => self.panel.length = value,
            SettingsField::Width => self.panel.width = value,
            SettingsField::Thickness => self.panel.thickness = value,
            SettingsField::Name => {}
        }
    }

    fn apply_name_buffer(&mut self) {
        self.panel.name = if self.buffer.is_empty() {
            None
        } else {
            Some(self.buffer.clone())
        };
    }

    /// The focused buffer as a positive number, if it is one.
    fn parsed_buffer(&self) -> Option<f64> {
        let value: f64 = self.buffer.replace(',', ".").parse().ok()?;
        if value.is_finite() && value > 0.0 {
            Some(value)
        } else {
            None
        }
    }

    /// Whether the length field is editable: the lock is off.
    pub fn length_editable(&self) -> bool {
        self.editable(SettingsField::Length)
    }

    /// Whether the width field is editable: the lock is off.
    pub fn width_editable(&self) -> bool {
        self.editable(SettingsField::Width)
    }

    /// Whether the thickness field is editable: the lock is off.
    pub fn thickness_editable(&self) -> bool {
        self.editable(SettingsField::Thickness)
    }
}

/// The panel settings modal overlay: dimensions with lock toggles and step
/// buttons, material, color, and OK/Cancel.
///
/// This gpui snapshot has no text-input element, so numeric entry uses step
/// buttons (±1/±10/±100 mm); `PanelSettingsState::apply` accepts any exact
/// value, so the data model loses nothing.
pub fn modal(root: &RootView, cx: &Context<RootView>) -> Div {
    let Some(settings) = &root.state.settings else {
        return div();
    };
    let t = Tokens::get();
    let panel = &settings.panel;
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .bg(rgba(t.overlay))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w_96()
                .bg(rgb(t.surface))
                .rounded_md()
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .text_color(rgb(t.ink))
                .child(div().text_lg().child("Panel Settings"))
                .child(dimension_row(SettingsField::Length, "Length", settings, cx))
                .child(dimension_row(SettingsField::Width, "Width", settings, cx))
                .child(dimension_row(
                    SettingsField::Thickness,
                    "Thickness",
                    settings,
                    cx,
                ))
                .child(name_row(settings, cx))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .child(div().w_20().child("Material"))
                        .child(material_button(
                            "Chipboard",
                            Material::Chipboard,
                            panel.material,
                            cx,
                        ))
                        .child(material_button("MDF", Material::Mdf, panel.material, cx)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .items_center()
                        .children(crate::theme::MATERIAL_SWATCHES.map(|color| swatch(color, cx))),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            div()
                                .id("cancel")
                                .px_3()
                                .py_1()
                                .bg(rgb(t.accent_soft))
                                .rounded_sm()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _e: &ClickEvent, _w, cx| {
                                    this.cancel_settings();
                                    cx.notify();
                                }))
                                .child("Cancel"),
                        )
                        .child(
                            div()
                                .id("ok")
                                .px_3()
                                .py_1()
                                .bg(rgb(t.accent))
                                .rounded_sm()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _e: &ClickEvent, _w, cx| {
                                    this.confirm_settings();
                                    cx.notify();
                                }))
                                .child("OK"),
                        ),
                ),
        )
}

/// The material selector button.
fn material_button(
    label: &'static str,
    material: Material,
    current: Material,
    cx: &Context<RootView>,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("material-{label}"))
        .px_2()
        .py_0p5()
        .rounded_xs()
        .cursor_pointer()
        .bg(if current == material {
            rgb(t.accent)
        } else {
            rgb(t.field)
        })
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                settings.panel.material = material;
            }
            cx.notify();
        }))
        .child(label)
}

/// One dimension row: label, focusable value, step buttons, and a lock
/// toggle. Clicking the value focuses it for keyboard entry; a locked
/// dimension is not focusable.
fn dimension_row(
    field: SettingsField,
    label: &'static str,
    settings: &PanelSettingsState,
    cx: &Context<RootView>,
) -> Div {
    let editable = settings.editable(field);
    let locked = !editable;
    let focused = settings.focus == Some(field);
    let value = div()
        .id(format!("value-{label}"))
        .w_24()
        .px_1()
        .rounded_xs()
        .when(focused, |value| value.bg(rgb(Tokens::get().field)))
        .when(editable, |value| {
            value
                .cursor_pointer()
                .on_click(cx.listener(move |this, _e, _w, cx| {
                    if let Some(settings) = this.state.settings.as_mut() {
                        settings.focus_field(field);
                    }
                    cx.notify();
                }))
        })
        .child(settings.display(field));
    let mut row = div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().w_20().child(label))
        .child(value);
    if editable {
        for step in [-100.0, -10.0, -1.0, 1.0, 10.0, 100.0] {
            row = row.child(step_button(field, label, step, cx));
        }
    }
    row.child(lock_toggle(field, locked, cx))
}

/// The optional name row: a focusable text field. An empty name is stored as
/// `None` when confirmed.
fn name_row(settings: &PanelSettingsState, cx: &Context<RootView>) -> Div {
    let focused = settings.focus == Some(SettingsField::Name);
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().w_20().child("Name"))
        .child(
            div()
                .id("value-Name")
                .w_48()
                .px_1()
                .rounded_xs()
                .cursor_pointer()
                .when(focused, |field| field.bg(rgb(Tokens::get().field)))
                .on_click(cx.listener(|this, _e, _w, cx| {
                    if let Some(settings) = this.state.settings.as_mut() {
                        settings.focus_field(SettingsField::Name);
                    }
                    cx.notify();
                }))
                .child(settings.display(SettingsField::Name)),
        )
}

/// A ±step button for one dimension. Stepping drops any keyboard focus and
/// applies immediately to the working copy.
fn step_button(
    field: SettingsField,
    label: &'static str,
    step: f64,
    cx: &Context<RootView>,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("step-{label}-{field:?}-{step}"))
        .px_1()
        .bg(rgb(t.field))
        .rounded_xs()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                settings.clear_focus();
                let panel = &mut settings.panel;
                let value = match field {
                    SettingsField::Length => panel.length,
                    SettingsField::Width => panel.width,
                    _ => panel.thickness,
                } + step;
                if value > 0.0 {
                    match field {
                        SettingsField::Length => panel.length = value,
                        SettingsField::Width => panel.width = value,
                        _ => panel.thickness = value,
                    }
                }
            }
            cx.notify();
        }))
        .child(if step > 0.0 {
            format!("+{step:.0}")
        } else {
            format!("{step:.0}")
        })
}

/// The lock toggle beside one dimension.
fn lock_toggle(field: SettingsField, locked: bool, cx: &Context<RootView>) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("lock-{field:?}"))
        .px_1()
        .rounded_xs()
        .cursor_pointer()
        .bg(if locked { rgb(t.lock) } else { rgb(t.field) })
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                let locks = &mut settings.panel.locks;
                match field {
                    SettingsField::Length => locks.length = !locks.length,
                    SettingsField::Width => locks.width = !locks.width,
                    SettingsField::Thickness => locks.thickness = !locks.thickness,
                    SettingsField::Name => {}
                }
                // Locking the field that is being edited closes it.
                if !settings.editable(field) {
                    settings.clear_focus();
                }
            }
            cx.notify();
        }))
        .child(if locked { "🔒" } else { "🔓" })
}

/// A color swatch for the panel's color.
fn swatch(color: u32, cx: &Context<RootView>) -> Stateful<Div> {
    div()
        .id(format!("swatch-{color}"))
        .w_6()
        .h_6()
        .rounded_sm()
        .cursor_pointer()
        .bg(rgb(color))
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                settings.panel.color = [
                    ((color >> 16) & 0xff) as u8,
                    ((color >> 8) & 0xff) as u8,
                    (color & 0xff) as u8,
                ];
            }
            cx.notify();
        }))
}
