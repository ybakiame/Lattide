//! Client-drawn desktop title bar. The host supplies the title and commands.
//! Call `frameless` before opening the window to avoid a second caption.
use crate::{
    Palette,
    icon::{self, icons},
    motion,
    scale::{self, ControlSize, space},
};
use nsh_core::{
    desktop::{MainWindowOptions, WindowControl, WindowFrameStyle, WindowMode},
    element::desktop::current_window,
    prelude::*,
};

pub const HEIGHT: f32 = 36.;
const CAPTION_WIDTH: f32 = 44.;

pub fn frameless(mut options: MainWindowOptions) -> MainWindowOptions {
    options.attributes.frame = Some(WindowFrameStyle::None);
    options
}

#[derive(Clone, Copy)]
pub struct Labels {
    pub minimize: &'static str,
    pub maximize: &'static str,
    pub restore: &'static str,
    pub close: &'static str,
}

impl Labels {
    pub const EN: Self = Self {
        minimize: "Minimize",
        maximize: "Maximize",
        restore: "Restore",
        close: "Close",
    };
    pub const ZH_CN: Self = Self {
        minimize: "最小化",
        maximize: "最大化",
        restore: "还原",
        close: "关闭窗口",
    };
}

fn caption(
    p: impl Palette,
    control: WindowControl,
    id: &'static str,
    label: &'static str,
    path: &'static str,
) -> impl IntoElement {
    let window = current_window();
    let close = control == WindowControl::Close;
    let ink = move || if close { p().on_danger } else { p().text };
    nsh_base::button()
        .test_id(id)
        .accessibility_label(move || Some(label.into()))
        .w(px(CAPTION_WIDTH))
        .h_full()
        .p_0()
        .flex_shrink_0()
        .text_color(move || p().muted)
        .bg(move || p().background.opacity(0.))
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                if close {
                    p().danger
                } else {
                    p().hover(p().background)
                }
            })
            .text_color(ink)
        })
        .active(move |s| {
            s.bg(move || {
                if close {
                    p().press(p().danger)
                } else {
                    p().press(p().background)
                }
            })
            .text_color(ink)
        })
        .focus_visible(move |s| s.ring(px(scale::RING)).ring_color(move || p().primary))
        // Native pointer presses use non-client hit testing. Keyboard and
        // accessibility invocations reach the semantic button instead.
        .on_press(move || match control {
            WindowControl::Minimize => window.minimize(),
            WindowControl::Maximize => window.set_mode(
                if window
                    .state()
                    .is_some_and(|s| s.mode == WindowMode::Maximized)
                {
                    WindowMode::Normal
                } else {
                    WindowMode::Maximized
                },
            ),
            WindowControl::Close => window.close(),
        })
        .child(
            view()
                .size_full()
                .window_control(control)
                .items_center()
                .justify_center()
                .child(icon::glyph(path, ControlSize::Regular.icon())),
        )
}

/// Put passive branding and text in `title`, and interactive commands in
/// `actions`. Both slots may contain any host elements, including an empty view.
pub fn title_bar(
    p: impl Palette,
    labels: Labels,
    title: impl IntoElement,
    actions: impl IntoElement,
) -> impl IntoElement {
    with_navigation(p, labels, view(), title, actions)
}

/// A leading group of commands separate from the draggable title. The host
/// sets a single frameless window and supplies any trailing application actions.
pub fn with_navigation(
    p: impl Palette,
    labels: Labels,
    navigation: impl IntoElement,
    title: impl IntoElement,
    actions: impl IntoElement,
) -> impl IntoElement {
    let window = current_window();
    let maximized = computed(move || {
        window
            .state()
            .is_some_and(|s| s.mode == WindowMode::Maximized)
    });
    view()
        .test_id("window.title")
        .flex_row()
        .h(|| px(HEIGHT.max(ControlSize::Compact.height_points() + space::SM)))
        .flex_shrink_0()
        .bg(move || p().background)
        .border_b(px(scale::LINE))
        .border_color(move || p().hairline)
        .child(
            view()
                .window_drag(false)
                .flex_shrink_0()
                .justify_center()
                .child(navigation),
        )
        .child(
            view()
                .test_id("window.drag")
                .window_drag(true)
                .h_full()
                .flex_1()
                .min_w_0()
                .flex_row()
                .items_center()
                .pl(px(space::MD))
                .overflow_hidden()
                .child(title),
        )
        .child(
            view()
                .window_drag(false)
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .pr_3()
                .child(actions),
        )
        .child(caption(
            p,
            WindowControl::Minimize,
            "window.minimize",
            labels.minimize,
            icons::MINUS,
        ))
        .child(dynamic(move || {
            let (label, path) = if maximized.get() {
                (labels.restore, "M8 5H19V16M5 8H16V19H5Z")
            } else {
                (labels.maximize, "M5 5H19V19H5Z")
            };
            caption(p, WindowControl::Maximize, "window.maximize", label, path)
        }))
        .child(caption(
            p,
            WindowControl::Close,
            "window.close",
            labels.close,
            icons::X,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn removes_frame_but_keeps_host_attributes() {
        let mut opts = MainWindowOptions::default();
        opts.attributes.resizable = Some(false);
        let result = frameless(opts);
        assert_eq!(result.attributes.frame, Some(WindowFrameStyle::None));
        assert_eq!(result.attributes.resizable, Some(false));
    }
}
