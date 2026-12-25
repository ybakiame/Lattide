use crate::ui::*;
use ::ui::scaled_text;
use lattide_config::Config;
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
    use lattide_config::Theme;
    let colors = move || draft.with(|c| lattide_desktop_shell::bar_palette(c.theme));
    let preset = move |id, label, theme| {
        crate::window_page::layout::choice(
            id,
            label,
            move || draft.with(|c| c.theme == theme),
            move || draft.update(|c| c.set_theme(theme)),
        )
    };
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    let preview = view()
        .rounded_lg()
        .bg(move || palette().primary.opacity(0.22))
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
                        .text_size(scaled_text(14.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    view()
                        .size(px(24.))
                        .rounded_md()
                        .items_center()
                        .justify_center()
                        .bg(move || color(colors().accent))
                        .child(
                            text("1")
                                .text_color(move || color(colors().base))
                                .text_size(scaled_text(13.)),
                        ),
                )
                .child(
                    text("2    3")
                        .text_color(move || color(colors().muted))
                        .text_size(scaled_text(13.)),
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
                        .text_size(scaled_text(13.)),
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
                    .text_size(scaled_text(13.)),
                )
        }))
        .child(
            view()
                .flex_row()
                .flex_1()
                .gap_2()
                .p_2()
                .child(
                    view()
                        .flex_1()
                        .rounded_md()
                        .bg(move || palette().panel.opacity(0.72)),
                )
                .child(
                    view()
                        .flex_1()
                        .rounded_md()
                        .bg(move || palette().panel.opacity(0.48)),
                ),
        );
    scroll().flex_1().min_h_0().child(
        view()
            .px_5()
            .py_3()
            .gap_4()
            .child(preview)
            .child(
                section("桌面预设").child(
                    setting_row(
                        palette,
                        "主题",
                        view()
                            .flex_row()
                            .gap_1()
                            .child(preset("theme-minamo", "Minamo", Theme::Minamo))
                            .child(preset("theme-yunagi", "Yunagi", Theme::Yunagi)),
                    )
                    .help("水面沿用窗口动效，夕凪使用暗色并关闭窗口过渡"),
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
                                    view()
                                        .flex_row()
                                        .gap_1()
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
    section("右侧组件 · 从左到右").child(each(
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
        .gap_1()
        .p_3()
        .rounded_lg()
        .bg(move || palette().tinted(palette().primary));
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
                .bg(move || {
                    let p = palette();
                    if active { p.primary } else { p.panel }
                })
                .child(when(icons, move || {
                    dynamic(move || match samples.with(|v| v[i].clone()) {
                        Some(src) => image(src).size(px(24.)).into_element(),
                        None => crate::shell::fallback_icon(name).into_element(),
                    })
                }))
                .child(text(name).text_size(scaled_text(15.)).text_color(move || {
                    let p = palette();
                    if active { p.on_primary } else { p.text }
                })),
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
