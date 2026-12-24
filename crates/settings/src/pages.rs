use crate::ui::*;
use ::ui::scaled_text;
use nhwm_config::Config;
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Windows,
    Bar,
    Launcher,
}

pub fn navigation(page: Signal<Page>, keys: impl Fn() + 'static) -> impl IntoElement {
    let tab = move |label, target| {
        button(
            label,
            move || page.get() == target,
            move || page.set(target),
        )
    };
    view()
        .flex_row()
        .items_center()
        .px_5()
        .py_2()
        .gap_2()
        .flex_shrink_0()
        .child(tab("窗口", Page::Windows))
        .child(tab("状态栏", Page::Bar))
        .child(tab("启动器", Page::Launcher))
        .child(view().flex_1())
        .child(button("快捷键", || false, keys))
}

pub fn bar(draft: Signal<Config>) -> impl IntoElement {
    let p = palette();
    let enabled = move || draft.with(|c| c.bar);
    let floating = move || draft.with(|c| c.bar_floating);
    let mode = move |label, f| {
        button(
            label,
            move || floating() == f,
            move || draft.update(|c| c.bar_floating = f),
        )
    };
    let toggle = switch(
        palette,
        || "顶部状态栏".into(),
        enabled,
        || false,
        move |v| draft.update(|c| c.bar = v),
    )
    .test_id("bar");
    use nhwm_desktop_shell::bar_palette::*;
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    let preview = view()
        .rounded_lg()
        .bg(p.primary.opacity(0.22))
        .overflow_hidden()
        .h(px(126.))
        .child(when(enabled, move || {
            let inset = move || {
                px(if floating() {
                    draft.with(|c| c.bar_margin as f32)
                } else {
                    0.
                })
            };
            view()
                .mt(inset)
                .mx(inset)
                .h(px(36.))
                .bg(color(BASE))
                .rounded(move || {
                    px(if floating() {
                        draft.with(|c| c.bar_radius as f32)
                    } else {
                        0.
                    })
                })
                .flex_row()
                .items_center()
                .px_4()
                .gap_3()
                .child(
                    text("NH")
                        .text_color(color(ACCENT))
                        .text_size(scaled_text(14.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    view()
                        .size(px(24.))
                        .rounded_md()
                        .items_center()
                        .justify_center()
                        .bg(color(ACCENT))
                        .child(
                            text("1")
                                .text_color(color(BASE))
                                .text_size(scaled_text(13.)),
                        ),
                )
                .child(
                    text("2    3")
                        .text_color(color(MUTED))
                        .text_size(scaled_text(13.)),
                )
                .child(view().flex_1())
                .child(
                    text("桌面设置")
                        .text_color(color(TEXT))
                        .text_size(scaled_text(13.)),
                )
                .child(view().flex_1())
                .child(
                    text("控制中心")
                        .text_color(color(ACCENT))
                        .text_size(scaled_text(13.)),
                )
                .child(
                    text("09:41")
                        .text_color(color(TEXT))
                        .text_size(scaled_text(13.)),
                )
        }))
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_2()
                .p_2()
                .child(view().flex_1().rounded_md().bg(p.panel.opacity(0.72)))
                .child(view().flex_1().rounded_md().bg(p.panel.opacity(0.48))),
        );
    scroll().flex_1().min_h_0().child(
        view().px_5().py_3().gap_4().child(preview).child(
            section("显示与布局")
                .child(
                    setting_row(palette, "顶部状态栏", toggle)
                        .help("全屏时自动隐藏")
                        .divided(true),
                )
                .child(when(enabled, move || {
                    view()
                        .child(
                            setting_row(
                                palette,
                                "显示模式",
                                view()
                                    .flex_row()
                                    .gap_1()
                                    .child(mode("贴边", false))
                                    .child(mode("悬浮圆角", true)),
                            )
                            .divided(true),
                        )
                        .child(when(floating, move || {
                            view()
                                .child(numeric_row(
                                    palette,
                                    "外边距",
                                    (2., 32., 1.),
                                    " px",
                                    move || draft.with(|c| c.bar_margin as f64),
                                    move |v| draft.update(|c| c.bar_margin = v as _),
                                ))
                                .child(numeric_row(
                                    palette,
                                    "状态栏圆角",
                                    (2., 18., 1.),
                                    " px",
                                    move || draft.with(|c| c.bar_radius as f64),
                                    move |v| draft.update(|c| c.bar_radius = v as _),
                                ))
                        }))
                })),
        ),
    )
}

pub fn launcher(draft: Signal<Config>) -> impl IntoElement {
    let icons = move || draft.with(|c| c.launcher_icons);
    let toggle = switch(
        palette,
        || "显示应用图标".into(),
        icons,
        || false,
        move |v| draft.update(|c| c.launcher_icons = v),
    )
    .test_id("launcher-icons");
    let p = palette();
    let samples = signal([None, None, None]);
    let started = std::cell::Cell::new(false);
    effect(move || {
        if icons() && !started.replace(true) {
            spawn(async move {
                if let Ok(values) = blocking(nhwm_desktop_shell::preview_icons).await {
                    samples.set(
                        values.map(|v| v.map(|buf| nsh_core::element::ImageSrc::rgba(32, 32, buf))),
                    );
                }
            });
        }
    });
    let mut preview = view().gap_1().p_3().rounded_lg().bg(p.tinted(p.primary));
    for (i, name) in ["记事本", "计算器", "命令提示符"].into_iter().enumerate() {
        let active = i == 0;
        preview = preview.child(
            view()
                .flex_row()
                .items_center()
                .h(px(40.))
                .px_3()
                .gap_3()
                .rounded_md()
                .bg(if active { p.primary } else { p.panel })
                .child(when(icons, move || {
                    dynamic(move || match samples.with(|v| v[i].clone()) {
                        Some(src) => image(src).size(px(24.)).into_element(),
                        None => crate::shell::fallback_icon(name).into_element(),
                    })
                }))
                .child(
                    text(name)
                        .text_size(scaled_text(15.))
                        .text_color(if active { p.on_primary } else { p.text }),
                ),
        );
    }
    scroll().flex_1().min_h_0().child(
        view().px_5().py_3().gap_4().child(preview).child(
            section("搜索结果").child(
                setting_row(palette, "显示应用图标", toggle)
                    .help("保存后，下次打开启动器时生效")
                    .divided(true),
            ),
        ),
    )
}
