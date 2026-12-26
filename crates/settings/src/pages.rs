mod bar_editor;
mod custom;
mod panels;
pub mod themes;
use crate::ui::*;
use ::ui::{icon, nav::nav_group_header, scaled_text};
use lattide_config::Config;
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Windows,
    Theme,
    Bar,
    Launcher,
}

pub fn sidebar(
    page: Signal<Page>,
    keys: impl Fn() + Copy + 'static,
    footer: impl IntoElement,
) -> impl IntoElement {
    let dest = move |label, glyph, target| {
        nav_button(
            label,
            glyph,
            move || page.get() == target,
            move || page.set(target),
        )
    };
    view()
        .w(px(212.))
        .flex_shrink_0()
        .bg(move || palette().sidebar)
        .border_r_1()
        .border_color(move || palette().hairline)
        .px_3()
        .py_4()
        .gap_4()
        .child(
            view()
                .flex_1()
                .min_h_0()
                .gap_4()
                .child(
                    view()
                        .gap_1()
                        .child(nav_group_header(palette, "桌面设置"))
                        .child(dest("窗口", icon::icons::COLUMNS, Page::Windows))
                        .child(::ui::button::nav_button_named(
                            palette,
                            "nav-theme",
                            "主题",
                            icon::icons::PALETTE,
                            move || page.get() == Page::Theme,
                            move || page.set(Page::Theme),
                        ))
                        .child(::ui::button::nav_button_named(
                            palette,
                            "nav-bar",
                            "状态栏",
                            icon::icons::SLIDERS,
                            move || page.get() == Page::Bar,
                            move || page.set(Page::Bar),
                        ))
                        .child(dest("启动器", icon::icons::SEARCH, Page::Launcher)),
                )
                .child(
                    view()
                        .gap_1()
                        .child(nav_group_header(palette, "快捷入口"))
                        .child(nav_button("快捷键", icon::icons::COMMAND, || false, keys)),
                ),
        )
        .child(footer)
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
        .py_2p5()
        .gap_2()
        .flex_shrink_0()
        .border_b_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().sidebar)
        .child(tab("窗口", Page::Windows))
        .child(labelled_button(
            "主题",
            "nav-theme",
            "主题",
            move || page.get() == Page::Theme,
            move || page.set(Page::Theme),
        ))
        .child(labelled_button(
            "状态栏",
            "nav-bar",
            "状态栏",
            move || page.get() == Page::Bar,
            move || page.set(Page::Bar),
        ))
        .child(tab("启动器", Page::Launcher))
        .child(view().flex_1())
        .child(button("快捷键", || false, keys))
}

fn desktop_preview(draft: Signal<Config>) -> impl IntoElement {
    let enabled = move || draft.with(|c| c.bar);
    let floating = move || draft.with(|c| c.bar_floating);
    let colors = move || draft.with(|c| lattide_desktop_shell::bar_palette(c.appearance()));
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    let tile = move |focused: bool| {
        view()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .justify_center()
            .rounded(move || px(draft.with(|c| c.effects.corner_radius.min(20) as f32)))
            .border(px(2.))
            .border_color(move || {
                draft.with(|c| {
                    if !c.effects.enabled {
                        return palette().hairline;
                    }
                    let hex = if focused {
                        &c.effects.active_border
                    } else {
                        &c.effects.inactive_border
                    };
                    color(nsh_ui_palette::operator::oklch::parse_hex(hex).unwrap_or_default())
                })
            })
            .bg(move || {
                color(if focused {
                    colors().tab_active
                } else {
                    colors().base
                })
            })
            .child(
                text(if focused { "聚焦" } else { "失焦" })
                    .text_size(scaled_text(13.))
                    .text_color(move || {
                        color(if focused {
                            colors().text
                        } else {
                            colors().muted
                        })
                    }),
            )
    };
    view()
        .rounded_xl()
        .border_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().primary.opacity(0.18))
        .overflow_hidden()
        .h(px(148.))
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
                .h(px(38.))
                .bg(move || color(colors().base))
                .rounded(move || {
                    px(if floating() {
                        draft.with(|c| c.bar_radius as f32)
                    } else {
                        0.
                    })
                })
                .flex_row()
                .items_center()
                .px_2()
                .overflow_hidden()
                .child(bar_editor::preview(draft))
        }))
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_3()
                .p_3()
                .child(tile(true))
                .child(tile(false)),
        )
}

#[derive(Clone, Copy, PartialEq)]
enum BarTab {
    Layout,
    Custom,
    Panels,
}

pub fn bar(draft: Signal<Config>) -> impl IntoElement {
    use BarTab::*;
    use lattide_config::Widget;
    let active = signal(Layout);
    let selected = signal(Widget::Clock);
    effect(move || {
        // A reload or deletion can invalidate both the board and the inspector.
        if let Widget::Custom(id) = selected.get()
            && draft.with(|c| c.custom(id).is_none())
        {
            selected.set(Widget::Clock);
        }
    });
    let tab = move |id, label, target| {
        option_button(
            palette,
            id,
            label,
            move || active.get() == target,
            move || active.set(target),
        )
    };
    view()
        .flex_1()
        .min_h_0()
        .max_w(px(760.))
        .child(
            view()
                .px_7()
                .pt_5()
                .pb_3()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().flex_1().min_w_0().child(::ui::chrome::page_header(
                    palette,
                    "状态栏",
                    move || -> SharedString {
                        match active.get() {
                            Layout => "布局、组件与点击行为",
                            Custom => "编辑与分享小组件",
                            Panels => "面板宽度、间距和装饰线",
                        }
                        .into()
                    },
                )))
                .child(
                    option_group(palette)
                        .child(tab("bar-layout", "布局与组件", Layout))
                        .child(tab("bar-custom", "自定义", Custom))
                        .child(tab("bar-panels", "弹出面板", Panels)),
                ),
        )
        .child(dynamic(move || {
            let tab = active.get();
            untracked(|| {
                let body = match tab {
                    Layout => bar_layout(draft, selected, active).into_element(),
                    Custom => custom::editor(draft, selected, active).into_element(),
                    Panels => panels::editor(draft).into_element(),
                };
                scroll()
                    .flex_1()
                    .min_h_0()
                    .child(view().px_7().pt_3().pb_6().child(body))
            })
        }))
}
fn bar_layout(
    draft: Signal<Config>,
    selected: Signal<lattide_config::Widget>,
    active: Signal<BarTab>,
) -> impl IntoElement {
    let enabled = move || draft.with(|c| c.bar);
    let floating = move || draft.with(|c| c.bar_floating);
    let mode = move |label, f| {
        option_button(
            palette,
            label,
            label,
            move || floating() == f,
            move || draft.update(|c| c.bar_floating = f),
        )
    };
    let title_option = move |action, id, label| {
        option_button(
            palette,
            id,
            label,
            move || draft.with(|c| c.title_action == action),
            move || draft.update(|c| c.title_action = action),
        )
    };
    use lattide_config::TitleAction;
    let toggle = switch(
        palette,
        || "顶部状态栏".into(),
        enabled,
        || false,
        move |v| draft.update(|c| c.bar = v),
    )
    .test_id("bar");
    let preview = desktop_preview(draft);
    view()
        .gap_6()
        .child(preview)
        .child(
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
                                option_group(palette)
                                    .child(mode("贴边", false))
                                    .child(mode("悬浮圆角", true)),
                            )
                            .divided(true),
                        )
                        .child(
                            setting_row(
                                palette,
                                "快捷键回显",
                                switch(
                                    palette,
                                    || "快捷键回显".into(),
                                    move || draft.with(|c| c.key_echo),
                                    || false,
                                    move |v| draft.update(|c| c.key_echo = v),
                                )
                                .test_id("key-echo"),
                            )
                            .help("在状态栏短暂显示 Lattide 快捷键和动作")
                            .divided(true),
                        )
                        .child(
                            setting_row(
                                palette,
                                "点击窗口标题",
                                option_group(palette)
                                    .child(title_option(
                                        TitleAction::Switcher,
                                        "title-switcher",
                                        "弹窗",
                                    ))
                                    .child(title_option(
                                        TitleAction::Sidebar,
                                        "title-sidebar",
                                        "侧栏",
                                    ))
                                    .child(title_option(
                                        TitleAction::Overview,
                                        "title-overview",
                                        "概览",
                                    )),
                            )
                            .help("弹窗和侧栏显示当前工作区，概览显示全部工作区")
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
        )
        .child(when(enabled, move || {
            bar_editor::editor(draft, selected, active)
        }))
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
    let samples = signal([None, None, None]);
    let started = std::cell::Cell::new(false);
    effect(move || {
        if icons() && !started.replace(true) {
            spawn(async move {
                if let Ok(values) = blocking(lattide_desktop_shell::preview_icons).await {
                    samples.set(
                        values.map(|v| v.map(|buf| nsh_core::element::ImageSrc::rgba(32, 32, buf))),
                    );
                }
            });
        }
    });
    let mut preview = view()
        .gap_2()
        .p_4()
        .rounded_xl()
        .border_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().tinted(palette().primary));
    let cursor = signal(0);
    for (i, (id, name)) in [
        ("sample-notes", "记事本"),
        ("sample-calculator", "计算器"),
        ("sample-terminal", "命令提示符"),
    ]
    .into_iter()
    .enumerate()
    {
        let leading = when(icons, move || {
            dynamic(move || match samples.with(|v| v[i].clone()) {
                Some(src) => image(src).size(px(26.)).into_element(),
                None => crate::shell::fallback_icon(name).into_element(),
            })
        });
        preview = preview.child(
            ::ui::search::result_row(
                palette,
                name,
                move || cursor.get() == i,
                || false,
                Some(leading.into_element()),
            )
            .test_id(id)
            .spoken(move || format!("预览 {name}").into())
            .on_press(move || cursor.set(i)),
        );
    }
    scroll().flex_1().min_h_0().child(
        view()
            .px_7()
            .py_6()
            .gap_6()
            .max_w(px(760.))
            .child(::ui::chrome::page_header(
                palette,
                "应用启动器",
                "点击示例预览选中效果，不会启动应用",
            ))
            .child(preview)
            .child(
                section("搜索结果").child(
                    setting_row(palette, "显示应用图标", toggle)
                        .help("保存后，下次打开启动器时生效")
                        .divided(true),
                ),
            ),
    )
}

#[cfg(test)]
mod widget_tests {
    use super::*;

    #[component]
    fn BarHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("bar-harness")
            .content(|| {
                let draft = signal(Config::parse(lattide_config::DEFAULT).unwrap());
                bar(draft)
            })
            .into_element()
    }

    #[test]
    fn reorder_and_disable_in_preview() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<BarHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(1040.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(3);
        app.wait_for_within("id:bar-cpu", wait).unwrap();
        app.press("id:bar-cpu").unwrap();
        app.press("id:widget-right").unwrap();
        app.wait_for_within("CPU 12%", wait).unwrap();
        app.press("id:widget-earlier").unwrap();
        app.press("id:bar-media").unwrap();
        app.press("id:widget-hide").unwrap();
        app.press("id:widget-middle").unwrap();
        app.wait_for_within("♪ 媒体", wait).unwrap();
    }
}
