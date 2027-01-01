use crate::{
    Palette, chrome,
    scale::{self, ControlSize, Type, space},
};
use nsh_core::prelude::*;

/// Use the same reactive note for the visible hint, input description and
/// invalid state. An error replaces the hint without moving the editor.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldNote {
    Help(SharedString),
    Error(SharedString),
}

impl FieldNote {
    pub fn text(&self) -> SharedString {
        match self {
            Self::Help(s) | Self::Error(s) => s.clone(),
        }
    }
    pub fn invalid(&self) -> bool {
        matches!(self, Self::Error(_))
    }
}

/// A full-width editor with an external label. Use a short localized change
/// marker and give the control its own accessible name. Short trailing
/// controls like switches use a flush setting_row instead.
pub fn aligned_row(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
    marker: impl Fn() -> Option<&'static str> + Copy + 'static,
    control: impl IntoElement,
    note: impl Fn() -> Option<FieldNote> + 'static,
) -> impl IntoElement {
    aligned_row_with_width(p, label, scale::FORM_LABEL, marker, control, note)
}

/// Give related fields the same label width in points. On narrow rows the
/// label moves above the control and no longer reserves a fixed column.
pub fn aligned_row_with_width(
    p: impl Palette,
    label: impl IntoReactive<SharedString>,
    label_width: f32,
    marker: impl Fn() -> Option<&'static str> + Copy + 'static,
    control: impl IntoElement,
    note: impl Fn() -> Option<FieldNote> + 'static,
) -> impl IntoElement {
    let width = signal(0.);
    let stacked = move || {
        let available = width.get();
        scale::stack_field(available)
            || (available > 0.
                && available < label_width + scale::metrics().field_gap + scale::FIELD)
    };
    let note = computed(note);
    let label = view()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .style_when(
            move || !stacked(),
            move |s| s.w(px(label_width)).min_h(|| ControlSize::Regular.height()),
        )
        .child(
            Type::Label
                .apply(label)
                .min_w_0()
                .flex_shrink(1.)
                .text_color(move || p().text),
        )
        .child(when(
            move || marker().is_some(),
            move || {
                Type::Caption
                    .apply(move || SharedString::from(marker().unwrap_or_default()))
                    .text_color(move || p().primary)
            },
        ));
    let body = view()
        .min_w_0()
        .gap(px(space::XS))
        .style_when(move || !stacked(), |s| s.flex_1())
        .child(control)
        .child(when(
            move || note.with(Option::is_some),
            move || {
                Type::Supporting
                    .apply(move || {
                        note.with(|v| v.as_ref().map(FieldNote::text).unwrap_or_default())
                    })
                    .text_color(move || {
                        if note.with(|v| v.as_ref().is_some_and(FieldNote::invalid)) {
                            p().error
                        } else {
                            p().muted
                        }
                    })
            },
        ));
    view()
        .flex_shrink_0()
        .flex_row()
        .items_start()
        .gap(scale::field_gap)
        .on_layout(move |b: &Bounds<Points>| width.set(b.size.width.0))
        .style_when(stacked, |s| s.flex_col().items_stretch().gap(px(space::SM)))
        .child(label)
        .child(body)
}

/// A single keyboard-operable disclosure. The summary stays visible when
/// collapsed, including errors or pending edits inside the section.
pub fn disclosure(
    p: impl Palette,
    id: &'static str,
    title: &'static str,
    summary: impl Fn() -> FieldNote + 'static,
    expanded: Signal<bool>,
    body: impl Fn() -> AnyElement + 'static,
) -> impl IntoElement {
    let summary = computed(summary);
    let trigger = chrome::disclosure_trigger(p, id, expanded)
        .accessibility_label(move || Some(format!("{title} · {}", summary.get().text()).into()))
        .mx(px(-space::SM))
        .px(px(space::SM))
        .min_h(|| ControlSize::Regular.height())
        .rounded(|| ControlSize::Regular.radius())
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .text_color(move || p().text)
        .child(Type::Section.apply(title))
        .child(
            Type::Supporting
                .apply(move || summary.get().text())
                .flex_1()
                .min_w_0()
                .text_color(move || {
                    if summary.get().invalid() {
                        p().error
                    } else {
                        p().muted
                    }
                }),
        )
        .child(chrome::disclosure_arrow(expanded));
    view()
        .flex_shrink_0()
        .border_t(px(scale::LINE))
        .border_color(move || p().hairline)
        .pt(scale::gap)
        .gap(scale::gap)
        .child(trigger)
        .child(chrome::reveal(move || expanded.get(), dynamic(body)))
}
