use crate::app::root::RootView;
use crate::document::Material;
use crate::document::Panel;
use crate::theme::Tokens;
use gpui::{
    div, prelude::*, rgb, rgba, ClickEvent, Context, Div, Stateful, StatefulInteractiveElement,
    Styled,
};

/// The panel settings modal's editable copy. The panel in the document is
/// untouched until the user confirms.
pub struct PanelSettingsState {
    /// The working copy the user edits.
    pub panel: Panel,
}

impl PanelSettingsState {
    /// A working copy of the panel's current state.
    pub fn from_panel(panel: &Panel) -> Self {
        Self {
            panel: panel.clone(),
        }
    }

    /// The edited panel, or `None` when any dimension is invalid
    /// (non-positive). This is the single validation point: the confirm
    /// action applies the result and does nothing when this is `None`.
    /// Locked dimensions are not editable in the modal, so their values
    /// pass through unchanged.
    pub fn apply(&self) -> Option<Panel> {
        let panel = self.panel.clone();
        if panel.length <= 0.0 || panel.width <= 0.0 || panel.thickness <= 0.0 {
            return None;
        }
        Some(panel)
    }

    /// Whether the length field is editable: the lock is off.
    pub fn length_editable(&self) -> bool {
        !self.panel.locks.length
    }

    /// Whether the width field is editable: the lock is off.
    pub fn width_editable(&self) -> bool {
        !self.panel.locks.width
    }

    /// Whether the thickness field is editable: the lock is off.
    pub fn thickness_editable(&self) -> bool {
        !self.panel.locks.thickness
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
                .child(dimension_row(
                    "Length",
                    panel.length,
                    0,
                    settings.length_editable(),
                    panel.locks.length,
                    cx,
                ))
                .child(dimension_row(
                    "Width",
                    panel.width,
                    1,
                    settings.width_editable(),
                    panel.locks.width,
                    cx,
                ))
                .child(dimension_row(
                    "Thickness",
                    panel.thickness,
                    2,
                    settings.thickness_editable(),
                    panel.locks.thickness,
                    cx,
                ))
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
                                .on_click(cx.listener(|this, _e: &ClickEvent, _w, _cx| {
                                    this.cancel_settings();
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
                                .on_click(cx.listener(|this, _e: &ClickEvent, _w, _cx| {
                                    this.confirm_settings();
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
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, _cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                settings.panel.material = material;
            }
        }))
        .child(label)
}

/// One dimension row: label, value, step buttons, and a lock toggle.
fn dimension_row(
    label: &'static str,
    value: f64,
    dimension: usize,
    editable: bool,
    locked: bool,
    cx: &Context<RootView>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(div().w_20().child(label))
        .child(div().w_20().child(format!("{value:.0} mm")))
        .when(editable, |row| {
            row.child(step_button(label, dimension, -100.0, cx))
                .child(step_button(label, dimension, -10.0, cx))
                .child(step_button(label, dimension, -1.0, cx))
                .child(step_button(label, dimension, 1.0, cx))
                .child(step_button(label, dimension, 10.0, cx))
                .child(step_button(label, dimension, 100.0, cx))
        })
        .child(lock_toggle(dimension, locked, cx))
}

/// A ±step button for one dimension.
fn step_button(
    label: &'static str,
    dimension: usize,
    step: f64,
    cx: &Context<RootView>,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("step-{label}-{dimension}-{step}"))
        .px_1()
        .bg(rgb(t.field))
        .rounded_xs()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, _cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                let panel = &mut settings.panel;
                let value = match dimension {
                    0 => panel.length,
                    1 => panel.width,
                    _ => panel.thickness,
                } + step;
                match dimension {
                    0 => panel.length = value,
                    1 => panel.width = value,
                    _ => panel.thickness = value,
                }
            }
        }))
        .child(if step > 0.0 {
            format!("+{step:.0}")
        } else {
            format!("{step:.0}")
        })
}

/// The lock toggle beside one dimension.
fn lock_toggle(dimension: usize, locked: bool, cx: &Context<RootView>) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("lock-{dimension}"))
        .px_1()
        .rounded_xs()
        .cursor_pointer()
        .bg(if locked { rgb(t.lock) } else { rgb(t.field) })
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, _cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                let locks = &mut settings.panel.locks;
                match dimension {
                    0 => locks.length = !locks.length,
                    1 => locks.width = !locks.width,
                    _ => locks.thickness = !locks.thickness,
                }
            }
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
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, _cx| {
            if let Some(settings) = this.state.settings.as_mut() {
                settings.panel.color = [
                    ((color >> 16) & 0xff) as u8,
                    ((color >> 8) & 0xff) as u8,
                    (color & 0xff) as u8,
                ];
            }
        }))
}
