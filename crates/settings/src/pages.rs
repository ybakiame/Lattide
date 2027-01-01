mod bar_editor;
mod custom;
mod panels;
pub(crate) mod presets;
mod themes;
mod transfer;
mod widget_preview;
use crate::ui::*;
use ::ui::{icon, scaled_text};
use lattide_config::Config;
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Layout,
    Windows,
    Rules,
    Bar,
    Desktop,
}

use ::ui::nav::Destination;
use icon::icons;
pub const DESTINATIONS: &[Destination<Page>] = &[
    Destination {
        key: Page::Layout,
        id: "nav-layout",
        group: "窗口管理",
        label: "布局",
        icon: icons::COLUMNS,
    },
    Destination {
        key: Page::Windows,
        id: "nav-windows",
        group: "窗口管理",
        label: "窗口",
        icon: icons::LAYERS,
    },
    Destination {
        key: Page::Rules,
        id: "nav-rules",
        group: "窗口管理",
        label: "规则",
        icon: icons::LIST,
    },
    Destination {
        key: Page::Bar,
        id: "nav-bar",
        group: "桌面环境",
        label: "状态栏",
        icon: icons::SLIDERS,
    },
    Destination {
        key: Page::Desktop,
        id: "nav-desktop",
        group: "桌面环境",
        label: "桌面",
        icon: icons::PALETTE,
    },
];

impl Page {
    pub fn changed(self, a: &Config, b: &Config) -> bool {
        macro_rules! changed { ($($key:ident),+) => { $(a.$key != b.$key)||+ } }
        match self {
            Self::Layout => changed!(
                gap,
                column_width,
                center,
                center_single,
                width_presets,
                dynamic_workspaces,
                workspace_names,
                workspace_layouts,
                page_columns,
                lock_tiled_size,
                tabs
            ),
            Self::Windows => {
                // Theme-derived borders are owned by Desktop until explicitly overridden.
                let mut effects = a.effects.clone();
                let flags = a.border_overrides();
                if !flags[0] {
                    effects.active_border.clone_from(&b.effects.active_border);
                }
                if !flags[1] {
                    effects
                        .inactive_border
                        .clone_from(&b.effects.inactive_border);
                }
                effects != b.effects
                    || flags != b.border_overrides()
                    || changed!(window_motion, scroll_ms, focus_ms, resize_ms)
            }
            Self::Rules => changed!(groups, window_groups, rules),
            Self::Bar => changed!(
                widgets_left,
                widgets_middle,
                widgets,
                build_source,
                external_enabled,
                widget_sources,
                custom_widgets,
                builtin_settings,
                widget_styles,
                title_action,
                bar,
                key_echo,
                bar_media,
                bar_floating,
                bar_margin,
                bar_radius
            ),
            Self::Desktop => changed!(
                window_motion,
                theme,
                theme_colors,
                interface,
                panels,
                launcher_icons
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum DesktopTab {
    Theme,
    Presets,
    Panels,
    Launcher,
}

pub fn desktop(
    draft: Signal<Config>,
    saved: Signal<Config>,
    undo: Signal<Option<lattide_config::Appearance>>,
    active: Signal<DesktopTab>,
    presets: presets::Editor,
) -> impl IntoElement {
    use DesktopTab::*;
    settings_page(
        "桌面",
        active,
        [
            (Theme, "desktop-theme", "主题"),
            (Panels, "desktop-panels", "面板"),
            (Launcher, "desktop-launcher", "启动器"),
            (Presets, "desktop-presets", "预设"),
        ],
        move |tab| match tab {
            Theme => themes::page(draft, saved, undo).into_element(),
            Presets => presets::page(presets).into_element(),
            Panels => panels::editor(draft).into_element(),
            Launcher => launcher(draft).into_element(),
        },
    )
}

fn bar_sample(draft: Signal<Config>) -> impl IntoElement {
    let enabled = move || draft.with(|c| c.bar);
    let floating = move || draft.with(|c| c.bar_floating);
    let colors = move || draft.with(|c| lattide_desktop_shell::bar_palette(c.appearance()));
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    when(enabled, move || {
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
    })
}

fn desktop_preview(draft: Signal<Config>) -> impl IntoElement {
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
    preview_frame().h(px(148.)).child(bar_sample(draft)).child(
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
    Library,
    Appearance,
    Permissions,
}

#[cfg(test)]
fn test_bar(draft: Signal<Config>) -> impl IntoElement {
    use ::ui::nav::{self, DesktopLabels, History};
    let history = signal(History::with_details(Page::Bar));
    provide_context(crate::SettingsHistory(history));
    nav::desktop(
        palette,
        "Lattide",
        DesktopLabels::ZH_CN,
        DESTINATIONS,
        history,
        |_| None,
        move |_| bar(draft, || {}).into_element(),
    )
}

pub fn bar(draft: Signal<Config>, open_panels: impl Fn() + Copy + 'static) -> impl IntoElement {
    use BarTab::*;
    use lattide_config::Widget;
    let active = signal(Layout);
    let selected = signal(Widget::Clock);
    let history = use_context::<crate::SettingsHistory>().expect("settings navigation");
    let library = custom::Editor::new(draft, selected, active, history);
    let ids =
        computed(move || draft.with(|c| c.custom_widgets.iter().map(|w| w.id).collect::<Vec<_>>()));
    effect(move || {
        let ids = ids.get();
        history
            .0
            .update(|h| h.retain_details(|_, id| ids.contains(&id)));
        if let Widget::Custom(id) = selected.get_untracked()
            && !ids.contains(&id)
        {
            selected.set(Widget::Clock);
        }
    });
    let detail = computed(move || history.0.with(|h| h.detail()));
    effect(move || {
        if let Some(id) = detail.get() {
            selected.set(Widget::Custom(id));
        }
    });
    let editing = computed(move || detail.get().is_some());
    settings_frame()
        .child(when(
            move || !editing.get(),
            move || {
                settings_header(
                    "状态栏",
                    active,
                    [
                        (Layout, "bar-layout", "编排"),
                        (Library, "bar-library", "组件库"),
                        (Appearance, "bar-appearance", "外观"),
                        (Permissions, "bar-permissions", "权限"),
                    ],
                )
            },
        ))
        .child(dynamic(move || {
            if editing.get() {
                return untracked(|| library.details().into_element());
            }
            let tab = active.get();
            untracked(|| {
                let body = match tab {
                    Layout => bar_editor::editor(draft, selected, active, history, open_panels)
                        .into_element(),
                    Library => library.catalog().into_element(),
                    Appearance => bar_appearance(draft).into_element(),
                    Permissions => custom::permissions(draft).into_element(),
                };
                settings_scroll(body).into_element()
            })
        }))
}

fn bar_appearance(draft: Signal<Config>) -> impl IntoElement {
    let enabled = move || draft.with(|c| c.bar);
    let floating = move || draft.with(|c| c.bar_floating);
    let mode = move |id, label, f| {
        option_button(
            palette,
            id,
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
    let preview = when(enabled, move || {
        preview_frame().pb_5().child(bar_sample(draft))
    });
    view().gap_4().child(preview).child(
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
                                .child(mode("bar-flush", "贴边", false))
                                .child(mode("bar-floating", "悬浮圆角", true)),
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
                            .child(numeric_row_named(
                                palette,
                                "bar-margin",
                                "外边距",
                                (2., 32., 1.),
                                " px",
                                move || draft.with(|c| c.bar_margin as f64),
                                move |v| draft.update(|c| c.bar_margin = v as _),
                            ))
                            .child(numeric_row_named(
                                palette,
                                "bar-radius",
                                "状态栏圆角",
                                (2., 18., 1.),
                                " px",
                                move || draft.with(|c| c.bar_radius as f64),
                                move |v| draft.update(|c| c.bar_radius = v as _),
                            ))
                    }))
            })),
    )
}

fn launcher(draft: Signal<Config>) -> impl IntoElement {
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
    let mut preview = preview_frame().gap_2().p_4();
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
    view()
        .gap_4()
        .child(preview)
        .child(
            text("点击示例只预览选中效果。")
                .text_size(scaled_text(13.5))
                .text_color(move || palette().muted),
        )
        .child(
            section("应用启动器").child(
                setting_row(palette, "显示应用图标", toggle)
                    .help("保存后，下次打开启动器时生效")
                    .divided(true),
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
                test_bar(draft)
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
        app.press("id:widget-done").unwrap();
        app.press("id:bar-media").unwrap();
        app.press("id:widget-hide").unwrap();
        app.press("id:widget-middle").unwrap();
        app.wait_for_within("潮汐 · 午后电台  ‹  Ⅱ  ›", wait)
            .unwrap();
    }
}
