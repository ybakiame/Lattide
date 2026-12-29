//! Pair decorative dots with visible state text. Badges carry their own label.
use crate::SurfacePalette;
use nsh_core::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusTone {
    Live,
    Ok,
    Busy,
    Warning,
    Idle,
    Down,
    Attention,
}

impl StatusTone {
    pub fn hollow(self) -> bool {
        matches!(self, Self::Down | Self::Attention)
    }

    fn color(self, p: SurfacePalette) -> AdaptiveColor {
        match self {
            Self::Live | Self::Ok => p.success,
            Self::Busy | Self::Warning | Self::Attention => p.warning,
            Self::Idle => p.muted,
            Self::Down => p.error,
        }
    }
}

pub fn status_dot(
    status: impl Fn() -> StatusTone + 'static,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    reduced: impl Fn() -> bool + Copy + 'static,
) -> AnyElement {
    let status = computed(status);
    let color = move || status.get().color(palette());
    view()
        .size(px(8.))
        .relative()
        .flex_shrink_0()
        .accessibility_elements_hidden(true)
        .child(when(
            move || status.get() == StatusTone::Live && !reduced(),
            move || {
                view()
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(color)
                    .animate_ping()
            },
        ))
        .child(
            view()
                .absolute()
                .inset_0()
                .rounded_full()
                .border_1()
                .border_color(color)
                .bg(move || {
                    if status.get().hollow() {
                        color().opacity(0.)
                    } else {
                        color()
                    }
                })
                .style_when(
                    move || status.get() == StatusTone::Busy && !reduced(),
                    |s| s.animate_pulse(),
                ),
        )
        .into_element()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Info,
    Success,
    Warning,
    Danger,
}

impl BadgeTone {
    pub(crate) fn colors(self, p: SurfacePalette) -> (AdaptiveColor, AdaptiveColor) {
        let role = match self {
            Self::Neutral => return (p.inset, p.muted),
            Self::Info => p.primary,
            Self::Success => p.success,
            Self::Warning => p.warning,
            Self::Danger => p.danger,
        };
        (p.tinted(role), role)
    }
}

pub fn badge(
    label: impl Into<SharedString>,
    tone: BadgeTone,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> Length + 'static,
) -> AnyElement {
    let label = label.into();
    badge_fn(move || label.clone(), tone, palette, radius)
}

/// Bind the text to a live count or localized label.
pub fn badge_fn(
    label: impl Fn() -> SharedString + 'static,
    tone: BadgeTone,
    palette: impl Fn() -> SurfacePalette + Copy + 'static,
    radius: impl Fn() -> Length + 'static,
) -> AnyElement {
    live_badge(label, move || tone, palette, radius).into_element()
}

pub(crate) fn live_badge(
    label: impl Fn() -> SharedString + 'static,
    tone: impl Fn() -> BadgeTone + Copy + 'static,
    palette: impl crate::Palette,
    radius: impl Fn() -> Length + 'static,
) -> nsh_core::element::View {
    view()
        .flex_shrink_0()
        .rounded(radius)
        .px_2()
        .py_0p5()
        .bg(move || tone().colors(palette()).0)
        .child(
            crate::scale::Type::Caption
                .apply(label)
                .text_color(move || tone().colors(palette()).1),
        )
}

/// A persistent feedback line next to the operation it describes. Keep it
/// outside scrolling content. Use one optional recovery action (e.g. undo)
/// and one short group of commands. Only the message is announced.
pub fn action_bar(
    p: impl crate::Palette,
    message: impl IntoReactive<SharedString>,
    tone: impl Fn() -> BadgeTone + Copy + 'static,
    recovery: impl IntoElement,
    commands: impl IntoElement,
) -> impl IntoElement {
    use crate::scale::{self, ControlSize, Type, space};
    view()
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(space::SM))
        .border_t(px(scale::LINE))
        .border_color(move || p().hairline)
        .pt(scale::gap)
        .style_when(scale::narrow, |s| s.flex_col().items_stretch())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(space::SM))
                .min_w_0()
                .min_h(|| ControlSize::Compact.height())
                .style_when(|| !scale::narrow(), |s| s.flex_1())
                .child(
                    Type::Supporting
                        .apply(message)
                        .role(AccessibilityRole::Status)
                        .accessibility_live_region(move || {
                            if tone() == BadgeTone::Danger {
                                nsh_core::LiveRegion::Assertive
                            } else {
                                nsh_core::LiveRegion::Polite
                            }
                        })
                        .text_color(move || tone().colors(p()).1)
                        .min_w_0()
                        .flex_1(),
                )
                .child(recovery),
        )
        .child(
            view()
                .flex_row()
                .justify_end()
                .flex_shrink_0()
                .child(commands),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_and_role_are_independent() {
        let p = crate::default_palette();
        use StatusTone::*;
        for (tone, hollow, color) in [
            (Live, false, p.success),
            (Ok, false, p.success),
            (Busy, false, p.warning),
            (Warning, false, p.warning),
            (Idle, false, p.muted),
            (Down, true, p.error),
            (Attention, true, p.warning),
        ] {
            assert_eq!(tone.hollow(), hollow);
            assert!(tone.color(p) == color);
        }
        for (tone, ink) in [
            (BadgeTone::Info, p.primary),
            (BadgeTone::Success, p.success),
            (BadgeTone::Warning, p.warning),
            (BadgeTone::Danger, p.danger),
        ] {
            assert!(tone.colors(p) == (p.tinted(ink), ink));
        }
        assert!(BadgeTone::Neutral.colors(p) == (p.inset, p.muted));
    }
}
