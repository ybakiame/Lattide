//! Controlled switches. The host applies the value reported by the native control.
use crate::{Palette, chrome, motion, scale};
use nsh_base::SwitchElement;
use nsh_core::prelude::*;

pub fn switch(
    palette: impl Palette,
    label: impl Fn() -> SharedString + 'static,
    checked: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_change: impl Fn(bool) + 'static,
) -> SwitchElement {
    let duration = || motion::duration(motion::FAST_MS, reduce_motion());
    // Keep the thumb on its actual side even when interaction is disabled.
    let checked = computed(checked);
    let disabled = computed(disabled);
    nsh_base::switch()
        .checked(move || checked.get())
        .hit_slop(EdgeInsets::all(px(scale::space::XS)))
        .disabled(move || disabled.get())
        .accessibility_label(move || Some(label()))
        .on_change(move |next: &bool| on_change(*next))
        .track_class(move || (!disabled.get()).then(|| "hover:ring-2 active:ring-4".into()))
        .track_style(move |s| {
            s.w(px(34.))
                .h(px(20.))
                .flex_shrink_0()
                .rounded_full()
                .justify_center()
                .border_1()
                .border_color(move || {
                    if checked.get() {
                        palette().primary
                    } else {
                        palette().border
                    }
                })
                .bg(move || {
                    if checked.get() {
                        palette().primary
                    } else {
                        palette().inset
                    }
                })
                .ring_color(move || palette().tinted_hover(palette().primary))
                .transition_colors()
                .ease_out()
                .duration(duration)
        })
        .thumb_class(move || {
            (!disabled.get() && !reduce_motion()).then(|| "active:scale-x-125".into())
        })
        .thumb_style(move |s| {
            s.size(px(14.))
                .ml(px(2.))
                .rounded_full()
                .origin_left()
                .checked(|s| s.origin_right())
                .translate_x(move || px(if checked.get() { 14. } else { 0. }))
                .bg(move || {
                    if checked.get() {
                        palette().on_primary
                    } else {
                        palette().muted
                    }
                })
                .transition()
                .duration(duration)
                .ease_out()
        })
        .rounded_full()
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .focus_visible(move |s| chrome::focus_ring(s, palette))
}

/// The label inherits the switch's text size and shares its activation target.
pub fn labeled_switch(
    palette: impl Palette,
    label: impl Fn() -> SharedString + 'static,
    checked: impl Fn() -> bool + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_change: impl Fn(bool) + 'static,
) -> SwitchElement {
    let label = computed(label);
    switch(palette, move || label.get(), checked, disabled, on_change)
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            crate::scale::Type::Emphasis
                .apply(move || label.get())
                .text_color(move || palette().text),
        )
}
