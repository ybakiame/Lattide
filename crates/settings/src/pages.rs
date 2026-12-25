use crate::ui::*;
use ::ui::{icon, motion, nav::nav_group_header, scaled_text};
use lattide_config::{Config, Theme};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Windows,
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
                        .child(dest("状态栏", icon::icons::SLIDERS, Page::Bar))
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
        .child(tab("状态栏", Page::Bar))
        .child(tab("启动器", Page::Launcher))
        .child(view().flex_1())
        .child(button("快捷键", || false, keys))
}

fn theme_card(
    draft: Signal<Config>,
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    theme: Theme,
) -> impl IntoElement {
    let selected = move || draft.with(|c| c.theme == theme);
    let colors = lattide_desktop_shell::bar_palette(theme);
    let swatch = |rgb| AdaptiveColor::rgb(rgb, rgb);
    nsh_base::button()
        .test_id(id)
        .accessibility_label(move || Some(format!("{title}，{subtitle}").into()))
        .selected(selected)
        .flex_1()
        .min_w_0()
        .p_4()
        .rounded_xl()
        .border(move || px(if selected() { 2. } else { 1. }))
        .border_color(move || {
            let p = palette();
            if selected() { p.primary } else { p.hairline }
        })
        .bg(move || {
            let p = palette();
            if selected() {
                p.tinted(p.primary)
            } else {
                p.inset.opacity(0.65)
            }
        })
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.tinted(p.primary)
                } else {
                    p.hover(p.inset)
                }
            })
        })
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            view()
                .w_full()
                .gap_2()
                .items_start()
                .child(
                    view()
                        .w_full()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            view()
                                .size(px(16.))
                                .rounded_full()
                                .bg(swatch(colors.accent))
                                .border_1()
                                .border_color(swatch(colors.base)),
                        )
                        .child(
                            view()
                                .size(px(16.))
                                .rounded_full()
                                .bg(swatch(colors.base))
                                .border_1()
                                .border_color(move || palette().border),
                        )
                        .child(
                            text(title)
                                .text_size(scaled_text(15.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || palette().text),
                        ),
                )
                .child(
                    text(subtitle)
                        .text_size(scaled_text(13.5))
                        .text_color(move || palette().muted),
                ),
        )
        .on_press(move || draft.update(|c| c.set_theme(theme)))
}

pub fn bar(draft: Signal<Config>) -> impl IntoElement {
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
    let toggle = switch(
        palette,
        || "顶部状态栏".into(),
        enabled,
        || false,
        move |v| draft.update(|c| c.bar = v),
    )
    .test_id("bar");
    let colors = move || draft.with(|c| lattide_desktop_shell::bar_palette(c.theme));
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    let preview = view()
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
                .px_4()
                .gap_3()
                .child(
                    text("LT")
                        .text_color(move || color(colors().accent))
                        .text_size(scaled_text(14.5))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    view()
                        .size(px(26.))
                        .rounded_md()
                        .items_center()
                        .justify_center()
                        .bg(move || color(colors().accent))
                        .child(
                            text("1")
                                .text_color(move || color(colors().base))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(scaled_text(13.5)),
                        ),
                )
                .child(
                    text("2    3")
                        .text_color(move || color(colors().muted))
                        .text_size(scaled_text(13.5)),
                )
                .child(
                    view().flex_1().min_w_0().items_center().child(
                        text(move || -> SharedString {
                            if draft.with(|c| c.key_echo) {
                                "Ctrl+Alt+L · 聚焦右列".into()
                            } else {
                                "桌面设置".into()
                            }
                        })
                        .truncate()
                        .text_color(move || color(colors().text))
                        .text_size(scaled_text(13.5)),
                    ),
                )
                .child(
                    text(move || {
                        draft.with(|c| {
                            visible(c)
                                .into_iter()
                                .map(|key| widget(key).sample)
                                .collect::<Vec<_>>()
                                .join("   ")
                        })
                    })
                    .text_color(move || color(colors().accent))
                    .text_size(scaled_text(13.5)),
                )
        }))
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_3()
                .p_3()
                .child(
                    view()
                        .flex_1()
                        .rounded_lg()
                        .border_1()
                        .border_color(move || color(colors().accent).opacity(0.45))
                        .bg(move || palette().panel.opacity(0.76)),
                )
                .child(
                    view()
                        .flex_1()
                        .rounded_lg()
                        .bg(move || palette().panel.opacity(0.48)),
                ),
        );
    scroll().flex_1().min_h_0().child(
        view()
            .px_7()
            .py_6()
            .gap_6()
            .max_w(px(760.))
            .child(page_header(
                "状态栏与主题",
                "切换桌面预设，定制顶部状态栏样式与右侧组件",
            ))
            .child(preview)
            .child(
                section("桌面预设")
                    .description("联动状态栏、列标签、界面配色与默认描边色，保留布局和应用规则")
                    .child(
                        view()
                            .flex_row()
                            .gap_3()
                            .px_5()
                            .pb_4()
                            .child(theme_card(
                                draft,
                                "theme-minamo",
                                "Minamo · 水面",
                                "青绿色点缀，保留流畅过渡",
                                Theme::Minamo,
                            ))
                            .child(theme_card(
                                draft,
                                "theme-yunagi",
                                "Yunagi · 夕凪",
                                "静谧暗色与淡紫点缀，关闭过渡",
                                Theme::Yunagi,
                            )),
                    ),
            )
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
            .child(when(enabled, move || widgets(draft))),
    )
}

struct WidgetRow {
    name: &'static str,
    sample: &'static str,
    ids: [&'static str; 3],
}
fn widget(key: &str) -> WidgetRow {
    let (name, sample, ids) = match key {
        "media" => (
            "媒体控制",
            "♪ 媒体",
            ["bar-media", "media-left", "media-right"],
        ),
        "center" => (
            "控制中心",
            "控制中心",
            ["bar-center", "center-left", "center-right"],
        ),
        "clock" => ("时钟", "09:41", ["bar-clock", "clock-left", "clock-right"]),
        "cpu" => (
            "CPU 使用率",
            "CPU 12%",
            ["bar-cpu", "cpu-left", "cpu-right"],
        ),
        "memory" => (
            "内存使用率",
            "内存 36%",
            ["bar-memory", "memory-left", "memory-right"],
        ),
        _ => unreachable!("validated widget"),
    };
    WidgetRow { name, sample, ids }
}
fn visible(c: &Config) -> Vec<&'static str> {
    c.widgets
        .iter()
        .filter(|key| key.as_str() != "media" || c.bar_media)
        .filter_map(|key| lattide_config::WIDGETS.into_iter().find(|&k| k == key))
        .collect()
}

fn toggle_widget(c: &mut Config, key: &str, enabled: bool) {
    if key == "media" {
        c.bar_media = enabled;
    }
    c.widgets.retain(|k| k != key);
    if enabled {
        c.widgets.push(key.into());
    }
}

fn move_widget(c: &mut Config, key: &str, direction: isize) {
    let order = visible(c);
    if let Some(i) = order.iter().position(|&k| k == key)
        && let Some(target) = i.checked_add_signed(direction).and_then(|i| order.get(i))
        && let Some(a) = c.widgets.iter().position(|k| k == key)
        && let Some(b) = c.widgets.iter().position(|k| k == *target)
    {
        c.widgets.swap(a, b);
    }
}

fn widgets(draft: Signal<Config>) -> impl IntoElement {
    section("右侧组件")
        .description("开启需要显示的模块，按从左到右的顺序排列")
        .child(each(
            move || {
                draft.with(|c| {
                    let mut rows = visible(c);
                    for key in lattide_config::WIDGETS {
                        if !rows.contains(&key) {
                            rows.push(key);
                        }
                    }
                    rows
                })
            },
            |key| *key,
            move |item, index| {
                let key = item.get();
                let WidgetRow {
                    name,
                    ids: [id, left, right],
                    ..
                } = widget(key);
                let count = move || draft.with(|c| visible(c).len());
                let active = move || index.get() < count();
                let order = move |label, id, step| {
                    labelled_button(
                        label,
                        id,
                        format!("{label}{name}"),
                        || false,
                        move || draft.update(|c| move_widget(c, key, step)),
                    )
                };
                setting_row(
                    palette,
                    name,
                    view()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(when(
                            move || active() && index.get() > 0,
                            move || order("左移", left, -1),
                        ))
                        .child(when(
                            move || index.get() + 1 < count(),
                            move || order("右移", right, 1),
                        ))
                        .child(
                            switch(
                                palette,
                                move || name.into(),
                                move || draft.with(|c| visible(c).contains(&key)),
                                || false,
                                move |v| draft.update(|c| toggle_widget(c, key, v)),
                            )
                            .test_id(id),
                        ),
                )
                .divided(true)
            },
        ))
}

#[test]
fn widget_order_and_visibility_roundtrip() {
    let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
    toggle_widget(&mut c, "cpu", true);
    move_widget(&mut c, "cpu", -1);
    move_widget(&mut c, "media", -1);
    assert_eq!(visible(&c), ["media", "center", "cpu", "clock"]);
    toggle_widget(&mut c, "media", false);
    assert_eq!(visible(&c), ["center", "cpu", "clock"]);
    assert!(!c.bar_media);
    toggle_widget(&mut c, "media", true);
    assert_eq!(visible(&c), ["center", "cpu", "clock", "media"]);
    assert!(c.bar_media);
    let saved = c.edit(lattide_config::DEFAULT).unwrap();
    assert_eq!(Config::parse(&saved).unwrap().widgets, c.widgets);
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
    for (i, name) in ["记事本", "计算器", "命令提示符"].into_iter().enumerate() {
        let active = i == 0;
        preview = preview.child(
            view()
                .flex_row()
                .items_center()
                .h(px(46.))
                .px_4()
                .gap_3()
                .rounded_lg()
                .bg(move || {
                    let p = palette();
                    if active { p.primary } else { p.panel }
                })
                .child(when(icons, move || {
                    dynamic(move || match samples.with(|v| v[i].clone()) {
                        Some(src) => image(src).size(px(26.)).into_element(),
                        None => crate::shell::fallback_icon(name).into_element(),
                    })
                }))
                .child(
                    text(name)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(scaled_text(15.))
                        .text_color(move || {
                            let p = palette();
                            if active { p.on_primary } else { p.text }
                        }),
                ),
        );
    }
    scroll().flex_1().min_h_0().child(
        view()
            .px_7()
            .py_6()
            .gap_6()
            .max_w(px(760.))
            .child(page_header(
                "应用启动器",
                "预览搜索结果样式与开始菜单图标显示",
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
        app.wait_for_within("id:cpu-left", wait).unwrap();
        app.press("id:cpu-left").unwrap();
        app.wait_for_within("♪ 媒体   控制中心   CPU 12%   09:41", wait)
            .unwrap();
        app.press("id:bar-media").unwrap();
        app.wait_for_within("控制中心   CPU 12%   09:41", wait)
            .unwrap();
        app.press("id:cpu-left").unwrap();
        app.wait_for_within("CPU 12%   控制中心   09:41", wait)
            .unwrap();
    }
}
