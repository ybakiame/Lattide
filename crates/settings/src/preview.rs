use crate::{rules::Scope, ui::palette};
use ::ui::scaled_text;
use lattide_config::{Backdrop, Config};
use nsh_core::prelude::*;

pub fn preview(
    draft: Signal<Config>,
    index: Signal<Scope>,
    preview_border: Signal<Option<(bool, u32)>>,
) -> impl IntoElement {
    let values = move || draft.with(|c| index.get().values(c));
    let enabled = move || {
        let (excluded, e) = values();
        !excluded && e.enabled
    };
    let radius = move || {
        if enabled() {
            let e = values().1;
            if e.caption_compat.is_forced() {
                8.
            } else {
                e.corner_radius as f32
            }
        } else {
            0.
        }
    };
    let sample = move |focused: bool| {
        let alpha = move || {
            let e = values().1;
            if !enabled() {
                100
            } else if focused {
                e.active
            } else {
                e.inactive
            }
        };
        let material = move || {
            if enabled() {
                values().1.material(focused)
            } else {
                Backdrop::Off
            }
        };
        let label = if focused { "聚焦" } else { "失焦" };
        let dim = move || {
            if !focused && enabled() {
                values().1.dim
            } else {
                0
            }
        };
        let ink = move || crate::ui::preview_foreground(dim());
        let dot = || {
            view()
                .size(px(7.))
                .rounded_full()
                .bg(move || palette().muted.opacity(0.55))
        };
        view()
            .flex_1()
            .min_w_0()
            .h(px(96.))
            .rounded(move || px(radius()))
            .border(px(2.))
            .border_color(move || {
                let p = palette();
                if !enabled() {
                    return p.hairline;
                }
                let e = values().1;
                if let Some((active, rgb)) = preview_border.get()
                    && focused == active
                {
                    return AdaptiveColor::rgb(rgb, rgb);
                }
                let raw = if focused {
                    e.active_border
                } else {
                    e.inactive_border
                };
                match raw
                    .strip_prefix('#')
                    .filter(|s| s.len() == 6)
                    .and_then(|s| u32::from_str_radix(s, 16).ok())
                {
                    Some(c) => AdaptiveColor::rgb(c, c),
                    None => p.error,
                }
            })
            .bg(move || {
                let p = palette();
                match material() {
                    Backdrop::Off => p.inset,
                    Backdrop::Mica => p.muted.opacity(0.32),
                    Backdrop::Acrylic => p.primary.opacity(0.35),
                }
            })
            .child(
                view()
                    .size_full()
                    .rounded(move || px((radius() - 2.).max(0.)))
                    .bg(move || palette().panel.opacity(alpha() as f32 / 100.))
                    .child(
                        view()
                            .size_full()
                            .rounded(move || px((radius() - 2.).max(0.)))
                            .bg(move || crate::ui::preview_shade().opacity(dim() as f32 / 100.))
                            .px_5()
                            .justify_center()
                            .gap_2()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(dot())
                                    .child(dot())
                                    .child(dot())
                                    .child(view().flex_1())
                                    .child(
                                        text(label)
                                            .text_color(ink)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(scaled_text(15.)),
                                    ),
                            )
                            .child(
                                text(move || -> SharedString {
                                    let name = match material() {
                                        Backdrop::Off => "无材质",
                                        Backdrop::Mica => "云母",
                                        Backdrop::Acrylic => "磨砂",
                                    };
                                    format!("{name} · {}%", alpha()).into()
                                })
                                .text_color(ink)
                                .text_size(scaled_text(13.5)),
                            ),
                    ),
            )
    };
    view()
        .gap_2p5()
        .flex_shrink_0()
        .child(
            view()
                .flex_row()
                .items_center()
                .child(
                    text("效果预览")
                        .text_size(scaled_text(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || palette().text),
                )
                .child(view().flex_1())
                .child(
                    text(move || -> SharedString {
                        let (excluded, e) = values();
                        if excluded {
                            "已排除接管".into()
                        } else if !e.enabled {
                            "效果已关闭".into()
                        } else if e.caption_compat.is_forced() {
                            "系统圆角 · 材质示意".into()
                        } else {
                            format!("圆角 {} px · 材质示意", e.corner_radius).into()
                        }
                    })
                    .text_size(scaled_text(13.5))
                    .text_color(move || palette().muted),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap_4()
                .rounded_xl()
                .border_1()
                .border_color(move || palette().hairline)
                .bg(move || palette().primary.opacity(0.12))
                .p_4()
                .child(sample(true))
                .child(sample(false)),
        )
}
