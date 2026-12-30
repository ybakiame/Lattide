//! Controlled settings declared at runtime. The host provides a validated,
//! ordered schema, live values, and the policy for updates and resetting.
mod choice;
mod draft;
mod layout;
pub use choice::Choice;
pub use draft::{Draft, SaveState};
pub use layout::{FieldNote, aligned_row, aligned_row_with_width, disclosure};

use crate::{
    Palette,
    input::input,
    picker::{ColorLabels, color_button},
    scale,
    setting::{numeric_row_named, setting_row},
    switch::switch,
};
pub use nsh_base::SelectItem;
use nsh_core::prelude::*;

/// The value exchanged with the host. Colors and choices use text.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Value {
    /// Switch state.
    Bool(bool),
    /// Whole units on a bounded slider.
    Number(i64),
    /// A literal, #RRGGBB color, or selected option value.
    Text(String),
}

/// How a field is presented. The host owns validation and defaults.
pub enum Control {
    /// A switch.
    Boolean,
    /// A slider with inclusive integer bounds, minimum below maximum.
    Number(i64, i64),
    /// A single-line editor.
    Text,
    /// An opaque color. Confirmation updates the host, cancellation discards.
    Color,
    /// Choose one value from the supplied list.
    Select(Vec<SelectItem>),
    /// Choose one icon, with its preview and title on every row.
    Icons(Vec<SelectItem>, fn(&str) -> AnyElement),
}

/// One declaration. Keep the key independent of the localized label.
pub struct Field {
    key: SharedString,
    label: SharedString,
    control: Control,
}

impl Field {
    /// Create a named field. Keys must be unique within a form.
    pub fn new(
        key: impl Into<SharedString>,
        label: impl Into<SharedString>,
        control: Control,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            control,
        }
    }
}

/// Render a declaration in order, once. Pass live value bindings. Rebuild
/// only when the schema or owning record changes. Field test IDs are
/// `prefix-0`, `prefix-1`, etc., independent of names and translations.
pub fn rows(
    p: impl Palette,
    prefix: &'static str,
    fields: impl IntoIterator<Item = Field>,
    colors: ColorLabels,
    read: impl Fn(&str) -> Value + Copy + 'static,
    write: impl Fn(&str, Value) + Copy + 'static,
) -> impl IntoElement {
    view().children(fields.into_iter().enumerate().map(|(index, field)| {
        let Field {
            key,
            label,
            control,
        } = field;
        let id = format!("{prefix}-{index}");
        let key = stored(key);
        let value = move || read(&key.get());
        let change = move |next| write(&key.get(), next);
        let text_value = move || match value() {
            Value::Text(s) => s,
            _ => String::new(),
        };
        let wide = matches!(
            control,
            Control::Text | Control::Select(_) | Control::Icons(..)
        );
        let field = match control {
            Control::Boolean => {
                let spoken = label.clone();
                switch(
                    p,
                    move || spoken.clone(),
                    move || matches!(value(), Value::Bool(true)),
                    || false,
                    move |v| change(Value::Bool(v)),
                )
                .test_id(&id)
                .into_element()
            }
            Control::Number(min, max) => {
                return numeric_row_named(
                    p,
                    id,
                    label,
                    (min as f64, max as f64, 1.),
                    "",
                    move || match value() {
                        Value::Number(n) => n as f64,
                        _ => min as f64,
                    },
                    move |next| change(Value::Number(next.round() as i64)),
                )
                .into_element();
            }
            Control::Text => input(p, label.clone())
                .test_id(id)
                .auto_correct(false)
                .value(text_value)
                .on_change(move |s| change(Value::Text(s.into())))
                .into_element(),
            Control::Color => color_button(
                p,
                id,
                label.clone(),
                colors,
                text_value,
                |_| {},
                move |color| change(Value::Text(color)),
            )
            .into_element(),
            Control::Select(_) | Control::Icons(_, _) => {
                let choice = Choice::new(id, label.clone());
                let (items, choice) = match control {
                    Control::Select(items) => (items, choice),
                    Control::Icons(items, render) => (items, choice.icons(render)),
                    _ => unreachable!(),
                };
                choice
                    .full_width()
                    .render(
                        p,
                        move || items.clone(),
                        text_value,
                        move |v| change(Value::Text(v.into())),
                    )
                    .into_element()
            }
        };
        if wide {
            setting_row(p, label, field)
                .field_width(scale::FIELD)
                .divided(true)
                .into_element()
        } else {
            setting_row(p, label, field).divided(true).into_element()
        }
    }))
}

#[cfg(test)]
mod tests;
