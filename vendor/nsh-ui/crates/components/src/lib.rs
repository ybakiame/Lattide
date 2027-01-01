//! Shared desktop presentation. Native controls own keyboard and accessibility behavior.
#![forbid(unsafe_code)]
use nsh_core::element::ComponentBuilder;
use nsh_core::prelude::Styled;
pub use nsh_ui_theme::{SegmentColors, Selection, SurfacePalette, mix, motion, tint, wash};

/// Center the contents and resolve pointer states from the live palette.
pub fn segment<C: Styled + ComponentBuilder>(
    control: C,
    selection: Selection,
    selected: impl Fn() -> bool + Clone + 'static,
    colors: impl Fn() -> SegmentColors + Clone + 'static,
) -> C {
    let hover_selected = selected.clone();
    let hover_colors = colors.clone();
    control
        .items_center()
        .justify_center()
        .transition_colors()
        .hover(move |s| s.bg(move || hover_colors().fill(selection, hover_selected(), false)))
        .active(move |s| s.bg(move || colors().fill(selection, selected(), true)))
}

use nsh_base::{SliderElement, SliderValue};
use nsh_core::prelude::{AdaptiveColor, SharedString, px};

/// Live application tokens for a single-value slider.
#[derive(Clone, Copy)]
pub struct SliderColors {
    pub track: AdaptiveColor,
    pub border: AdaptiveColor,
    pub primary: AdaptiveColor,
    pub thumb: AdaptiveColor,
}

/// Keep intermediate changes separate from committed values. The host owns
/// the automation ID, surrounding layout and motion policy.
pub fn slider(
    (min, max, step): (f64, f64, f64),
    value: impl Fn() -> f64 + 'static,
    disabled: impl Fn() -> bool + 'static,
    label: impl Fn() -> SharedString + 'static,
    preview: impl Fn(f64) + 'static,
    commit: impl Fn(f64) + 'static,
    style: SliderStyle<
        impl Fn() -> SliderColors + Copy + 'static,
        impl Fn() -> f32 + Copy + 'static,
    >,
) -> SliderElement {
    let SliderStyle {
        colors,
        thickness,
        duration,
    } = style;
    let duration = move || motion::duration(duration(), nsh_core::prelude::reduce_motion());
    let disabled = nsh_core::prelude::computed(disabled);
    nsh_base::slider()
        .value(move || Some(SliderValue::Single(value())))
        .min(min)
        .max(max)
        .step(step)
        .disabled(move || disabled.get())
        .disabled_style(|s| s.opacity(scale::DISABLED))
        .accessibility_label(move || Some(label()))
        .on_change(move |v: &SliderValue| preview(v.start()))
        .on_change_end(move |v: &SliderValue| commit(v.start()))
        .w_full()
        .track_style(|s| s.w_full().h(px(scale::space::XL)).justify_center())
        .indicator_style(move |s| {
            s.w_full()
                // An inset border paints across the thumb on GTK. Draw the
                // rail edge behind its contents without changing the hit area.
                .h(px((thickness - 2. * scale::LINE).max(scale::LINE)))
                .rounded_full()
                .bg(move || colors().track)
                .ring(px(scale::LINE))
                .ring_color(move || colors().border)
        })
        .range_style(move |s| s.h_full().rounded_full().bg(move || colors().primary))
        .thumb_style(move |s| {
            s.size(px(16.0))
                .rounded_full()
                .bg(move || colors().thumb)
                .border_2()
                .border_color(move || colors().primary)
                .transition_transform()
                .ease_out()
                .duration(duration)
                .ring_color(move || colors().primary)
                .ring_offset(px(scale::RING))
                .ring_offset_color(move || colors().thumb)
        })
        // A press anywhere on the rail drives the same native dragging state.
        .thumb_class(move || {
            if disabled.get() { return None; }
            Some(if duration() == 0. {
                "focus-visible:ring-2 group-hover:ring-1 data-dragging:ring-2"
            } else {
                "focus-visible:ring-2 group-hover:scale-110 data-dragging:scale-125 data-dragging:ring-1"
            }.into())
        })
}

pub struct SliderStyle<C, D> {
    pub colors: C,
    pub thickness: f32,
    pub duration: D,
}
pub mod appearance;
pub mod arrange;
pub mod button;
pub mod callout;
pub mod chip;
pub mod chrome;
#[cfg(feature = "code-editor")]
pub mod code_editor;
pub mod data;
pub mod form;
pub mod icon;
pub mod input;
pub mod keycap;
pub mod list;
pub mod markdown;
pub mod nav;
mod palette_bridge;
pub mod picker;
pub mod popup;
pub mod scale;
pub mod search;
pub mod setting;
pub mod status;
pub mod switch;
pub mod table;
pub mod title_bar;

pub use palette_bridge::{default_palette, operator_palette, operator_palette_pair, slider_colors};

/// Host text scale relative to the default typography.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextScale(pub f32);

impl Default for TextScale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// A type step at the operator's text size: a binding, so every text
/// follows a change at once. Whole points keep glyphs crisp.
pub fn scaled_text(points: f32) -> impl Fn() -> nsh_core::prelude::Length + Copy + 'static {
    move || {
        let factor = nsh_core::prelude::global::<TextScale>().get().0;
        nsh_core::prelude::px((points * factor).round()).into()
    }
}

/// A live surface palette shared by the bindings in a control.
pub trait Palette: Fn() -> SurfacePalette + Copy + 'static {}
impl<P: Fn() -> SurfacePalette + Copy + 'static> Palette for P {}

fn feedback(p: impl Palette) -> nsh_base::ButtonElement {
    use nsh_core::prelude::*;
    nsh_base::button()
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || p().text.opacity(wash::HOVER)))
        .active(move |s| s.bg(move || p().text.opacity(wash::PRESS)))
        .focus_visible(move |s| chrome::focus_ring(s, p))
}
