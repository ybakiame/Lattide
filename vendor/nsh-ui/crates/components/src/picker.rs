//! Shared OKLCH editor. The host supplies the popover, draft and save policy.
use crate::scale::{self, ControlSize};
use nsh_base::{ColorChannel, ColorFieldElement, ColorFormat, ColorPickerElement, ColorSpace};
use nsh_core::{element::StyleRefinement, prelude::*};

pub fn picker() -> ColorPickerElement {
    nsh_base::color_picker().format(ColorFormat::Oklch)
}

pub fn field(label: impl Fn() -> SharedString + 'static) -> ColorFieldElement {
    nsh_base::color_field()
        .format(ColorFormat::Oklch)
        .accessibility_label(move || Some(label()))
        .w_full()
        .border_1()
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub muted: AdaptiveColor,
    pub raised: AdaptiveColor,
    pub border: AdaptiveColor,
}

#[derive(Clone, Copy)]
pub enum Label {
    Area,
    Lightness,
    Chroma,
    Hue,
    Hex,
    InvalidHex,
}

/// A saturation/value plane followed by three keyboard-accessible channels.
/// The last argument sets label width and channel hit height in points.
/// Use live tokens so a draft can re-theme the window without losing focus.
pub fn controls(
    label: impl Fn(Label) -> SharedString + Copy + 'static,
    colors: impl Fn() -> Colors + Copy + 'static,
    radius: impl Fn() -> Length + Copy + 'static,
    caption: impl Fn() -> Length + Copy + 'static,
    (label_width, channel_height): (f32, f32),
) -> impl IntoElement {
    let thumb = move |s: StyleRefinement| {
        s.size(px(16.0))
            .rounded_full()
            .border_2()
            .border_color(move || colors().raised)
            .ring(px(1.0))
            .ring_color(move || colors().border)
            .shadow_md()
    };
    let channels = [
        (
            "color-picker-lightness",
            Label::Lightness,
            ColorChannel::Lightness,
        ),
        ("color-picker-chroma", Label::Chroma, ColorChannel::Chroma),
        ("color-picker-hue", Label::Hue, ColorChannel::Hue),
    ];
    view()
        .w_full()
        .flex_col()
        .gap_2()
        .child(
            nsh_base::color_area()
                .test_id("color-picker-area")
                .accessibility_label(move || Some(label(Label::Area)))
                .w_full()
                .h_32()
                .fill_thumb(true)
                .panel_style(move |s| s.rounded(radius))
                .thumb_style(thumb)
                .thumb_class("focus-visible:ring-2"),
        )
        .children(channels.map(|(id, key, channel)| {
            view()
                .w_full()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || label(key))
                        .w(px(label_width))
                        .flex_shrink_0()
                        .text_size(caption)
                        .text_color(move || colors().muted),
                )
                .child(
                    nsh_base::color_slider()
                        .test_id(id)
                        .color_space(ColorSpace::Oklch)
                        .channel(channel)
                        .accessibility_label(move || Some(label(key)))
                        .flex_1()
                        .h(px(channel_height))
                        .px_2()
                        .justify_center()
                        .fill_thumb(true)
                        .track_style(|s| s.h_2p5().rounded_full())
                        .thumb_style(thumb)
                        .thumb_class("focus-visible:ring-2"),
                )
        }))
}

/// Deliver the latest draft once per frame. Passing None cancels a pending
/// preview when the host commits, discards or replaces the draft.
pub fn frame_preview<T: 'static>(apply: impl Fn(T) + Copy + 'static) -> impl Fn(Option<T>) + Copy {
    let pending = stored(None::<T>);
    let scheduled = stored(false);
    move |value: Option<T>| {
        let cancel = value.is_none();
        pending.replace(value);
        if cancel || scheduled.replace(true) {
            return;
        }
        request_animation_frame(move |_| {
            scheduled.replace(false);
            if let Some(next) = pending.replace(None) {
                apply(next);
            }
        });
    }
}

/// A named swatch with a stable slot ID and a visible keyboard focus ring.
pub fn swatch(
    index: usize,
    color: Hsla,
    label: SharedString,
    colors: impl Fn() -> Colors + Copy + 'static,
    focus: impl Fn() -> AdaptiveColor + Copy + 'static,
) -> nsh_base::ColorSwatchElement {
    nsh_base::color_swatch()
        .test_id(&format!("color-picker-swatch-{index}"))
        .color(color)
        .accessibility_label(Some(label))
        .size(px(24.0))
        .rounded_full()
        .border_2()
        .border_color(move || colors().raised)
        .selected_style(move |s| s.border_color(colors().muted))
        .hover(move |s| s.border_color(move || colors().border))
        .focus_visible(move |s| s.ring(px(scale::RING)).ring_color(focus()))
}

/// Localized labels and named RGB presets for the compact editor.
#[derive(Clone, Copy)]
pub struct ColorLabels {
    pub channel: fn(Label) -> SharedString,
    pub presets: &'static [(u32, &'static str)],
    pub cancel: &'static str,
    pub confirm: &'static str,
}

fn hex_value(input: &str) -> Option<u32> {
    let s = input.trim();
    nsh_ui_color::parse_digits(s.strip_prefix('#').unwrap_or(s))
}

fn rgb_value(color: Hsla) -> u32 {
    nsh_core::Color::from(color).0 >> 8
}

/// Edit an opaque RGB value. Preview is cleared on every dismissal. Only
/// confirmation calls the host's change handler, with a #RRGGBB string.
pub fn color_button(
    palette: impl crate::Palette,
    id: impl Into<SharedString>,
    title: impl Into<SharedString>,
    labels: ColorLabels,
    value: impl Fn() -> String + Copy + 'static,
    preview: impl Fn(Option<u32>) + Copy + 'static,
    change: impl Fn(String) + 'static,
) -> impl IntoElement {
    use crate::button::{ButtonVariant, button};
    use nsh_base::{ColorPickerEvent, PopoverEvent};
    let open = signal(false);
    let current = move || nsh_ui_color::parse_hex(&value()).unwrap_or_default();
    let draft = signal(Hsla::from(rgb(0)));
    let chosen = move || rgb_value(draft.get());
    let close = move || {
        open.set(false);
        preview(None);
    };
    let hex = signal(String::new());
    let invalid = move || hex.with(|s| hex_value(s).is_none());
    let change = stored(change);
    let submit = move || {
        if !open.get_untracked() {
            return;
        }
        if let Some(next) = hex.with_untracked(|s| hex_value(s)) {
            close();
            if next != current() {
                change.with(|apply| apply(format!("#{next:06X}")));
            }
        }
    };
    let colors = move || {
        let p = palette();
        Colors {
            muted: p.muted,
            raised: p.raised,
            border: p.border,
        }
    };
    let sample = move |editing: bool| {
        view()
            .size(px(22.))
            .rounded_full()
            .border_1()
            .border_color(move || palette().border)
            .bg(move || {
                let c = if editing { chosen() } else { current() };
                AdaptiveColor::rgb(c, c)
            })
    };
    let title = title.into();
    let spoken = title.clone();
    let trigger = nsh_base::button()
        .test_id(&id.into())
        .accessibility_label(move || Some(format!("{spoken} {}", value()).into()))
        .flex_row()
        .items_center()
        .gap_2()
        .px(|| px(ControlSize::Regular.padding()))
        .h(|| ControlSize::Regular.height())
        .rounded(|| ControlSize::Regular.radius())
        .bg(move || crate::chrome::field_fill(palette()))
        .border_1()
        .border_color(move || palette().border)
        .hover(move |s| s.bg(move || palette().hover(crate::chrome::field_fill(palette()))))
        .focus_visible(move |s| crate::chrome::focus_ring(s, palette))
        .child(sample(false))
        .child(
            crate::scale::Type::Data
                .apply(value)
                .text_color(move || palette().text),
        );

    nsh_base::popover()
        .open(move || Some(open.get()))
        .placement(Placement::Bottom)
        .align(Align::End)
        .offset(px(4.))
        .margin(px(8.))
        .on_open_change(move |e: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = e {
                if *next {
                    hex.set(format!("#{:06X}", current()));
                    draft.set(rgb(current()).into());
                    open.set(true);
                } else {
                    close();
                }
            }
        })
        .popup_style(move |s| crate::chrome::popup_surface(s, palette, scale::overlay_radius).p_3())
        .trigger(trigger)
        .child(
            picker()
                .test_id("color-picker")
                .w(px(284.))
                .gap_2()
                .value(move || Some(draft.get()))
                .on_change(move |e: &ColorPickerEvent| {
                    if let ColorPickerEvent::Change(color, _) = e
                        && open.get_untracked()
                    {
                        draft.set(*color);
                        hex.set(format!("#{:06X}", rgb_value(*color)));
                        preview(Some(rgb_value(*color)));
                    }
                })
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            crate::scale::Type::Section
                                .apply(title)
                                .flex_1()
                                .text_color(move || palette().text),
                        )
                        .child(sample(true))
                        .child(
                            crate::scale::Type::Data
                                .apply(move || format!("#{:06X}", chosen()))
                                .test_id("color-picker-value")
                                .text_color(move || palette().text),
                        ),
                )
                .child(controls(
                    labels.channel,
                    colors,
                    || px(8.).into(),
                    crate::scaled_text(ControlSize::Compact.font()),
                    (42., 24.),
                ))
                .child(
                    view().flex_row().justify_between().children(
                        labels
                            .presets
                            .iter()
                            .enumerate()
                            .map(move |(i, &(c, name))| {
                                swatch(i, rgb(c).into(), name.into(), colors, move || {
                                    palette().primary
                                })
                            }),
                    ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            view().flex_1().min_w_0().child(
                                crate::input::input(palette, (labels.channel)(Label::Hex))
                                    .test_id("color-picker-hex")
                                    .auto_correct(false)
                                    .monospace()
                                    .value(move || hex.get())
                                    .invalid(invalid)
                                    .on_change(move |s| {
                                        hex.set(s.into());
                                        if let Some(value) = hex_value(s) {
                                            draft.set(rgb(value).into());
                                            preview(Some(value));
                                        }
                                    })
                                    .on_submit(move |_| submit()),
                            ),
                        )
                        .pt_1()
                        .child(
                            button(palette, labels.cancel)
                                .test_id("color-picker-cancel")
                                .on_press(close),
                        )
                        .child(
                            button(palette, labels.confirm)
                                .variant(ButtonVariant::Primary)
                                .test_id("color-picker-confirm")
                                .disabled(invalid)
                                .on_press(submit),
                        ),
                )
                .child(when(invalid, move || {
                    crate::scale::Type::Supporting
                        .apply((labels.channel)(Label::InvalidHex))
                        .test_id("color-picker-error")
                        .text_color(move || palette().error)
                })),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_accepts_only_six_ascii_digits_with_optional_hash() {
        for value in ["  #aB03fe ", "ab03FE", " AB03FE"] {
            assert_eq!(hex_value(value), Some(0xAB03FE));
        }
        for value in [
            "", "#123", "##123456", "ABCDEF00", "0x11aa", "+12345", "ab 123", "ＡBCDEF",
        ] {
            assert_eq!(hex_value(value), None);
        }
    }
    #[test]
    fn picker_preserves_rgb_channels() {
        for c in [0, 0xffffff, 0x76dacc, 0x414855, 0xfb7185, 0x123456] {
            assert_eq!(rgb_value(rgb(c).into()), c);
        }
    }
}
