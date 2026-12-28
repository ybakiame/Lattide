pub(crate) mod layout;
mod tabs;
use crate::{preview, rules, ui::*};
use lattide_config::{Backdrop, CaptionCompat, Config};
use nsh_core::prelude::*;

pub fn page(draft: Signal<Config>, index: Signal<rules::Scope>) -> impl IntoElement {
    macro_rules! number {
        ($label:literal,$lo:literal,$hi:literal,$step:literal,$unit:literal,$item:ident) => {
            numeric_row(
                palette,
                $label,
                ($lo, $hi, $step),
                $unit,
                move || draft.with(|c| c.$item as f64),
                move |n| draft.update(|c| c.$item = n as _),
            )
        };
    }
    let scoped = move || draft.with(|c| index.get().values(c).1);
    macro_rules! assign {
        ($key:ident,$v:expr) => {
            draft.update(|c| {
                if index.get() != rules::Scope::Global {
                    if let Some(r) = index.get().style(c) {
                        r.$key = Some($v);
                    }
                } else {
                    c.effects.$key = $v
                }
            })
        };
    }
    macro_rules! effect {
        ($label:literal,$lo:literal,$hi:literal,$step:literal,$unit:literal,$key:ident) => {
            numeric_row(
                palette,
                $label,
                ($lo, $hi, $step),
                $unit,
                move || scoped().$key as f64,
                move |n| assign!($key, n as _),
            )
        };
    }
    let choices = |focused: bool| {
        let material = |name, b| {
            let id = match (focused, b) {
                (true, Backdrop::Off) => "聚焦关闭",
                (true, Backdrop::Mica) => "聚焦云母",
                (true, Backdrop::Acrylic) => "聚焦磨砂",
                (false, Backdrop::Off) => "失焦关闭",
                (false, Backdrop::Mica) => "失焦云母",
                (false, Backdrop::Acrylic) => "失焦磨砂",
            };
            option_button_named(
                palette,
                id,
                name,
                id,
                move || scoped().material(focused) == b,
                move || {
                    draft.update(|c| {
                        let (active, inactive) = if index.get() == rules::Scope::Global {
                            (
                                &mut c.effects.active_backdrop,
                                &mut c.effects.inactive_backdrop,
                            )
                        } else if let Some(r) = index.get().style(c) {
                            (&mut r.active_backdrop, &mut r.inactive_backdrop)
                        } else {
                            return;
                        };
                        *(if focused { active } else { inactive }) = Some(b);
                    })
                },
            )
        };
        option_group(palette)
            .child(material("关闭", Backdrop::Off))
            .child(material("云母", Backdrop::Mica))
            .child(material("磨砂", Backdrop::Acrylic))
    };
    let enabled = switch(
        palette,
        || "启用效果".into(),
        move || scoped().enabled,
        || false,
        move |v| assign!(enabled, v),
    )
    .test_id("effects");
    let preview_border = signal(None);
    let labels = color_labels();
    let border = move |focused: bool, color: String| {
        if index.get() == rules::Scope::Global {
            draft.update(|c| c.set_border(focused, Some(color)));
        } else if focused {
            assign!(active_border, color)
        } else {
            assign!(inactive_border, color)
        }
    };
    let border_row = move |focused: bool, label, id, reset| {
        let control = ::ui::picker::color_button(
            palette,
            id,
            label,
            labels,
            move || {
                if focused {
                    scoped().active_border
                } else {
                    scoped().inactive_border
                }
            },
            move |color| preview_border.set(color.map(|rgb| (focused, rgb))),
            move |s| border(focused, s),
        );
        setting_row(
            palette,
            label,
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(
                    move || {
                        index.get() == rules::Scope::Global
                            && draft.with(|c| c.border_overrides()[usize::from(!focused)])
                    },
                    move || {
                        labelled_button(
                            "跟随主题",
                            reset,
                            format!("{label}跟随主题"),
                            || false,
                            move || draft.update(|c| c.set_border(focused, None)),
                        )
                    },
                ))
                .child(control),
        )
        .divided(true)
    };
    let visuals = section("窗口效果")
        .hidden_when(move || {
            draft.with(|c| match index.get() {
                rules::Scope::Global => false,
                rules::Scope::Group(i) => i >= c.groups.len(),
                rules::Scope::App(i) => i >= c.rules.len(),
            })
        })
        .child(
            setting_row(palette, "启用效果", enabled)
                .help("关闭后仍可平铺窗口")
                .divided(true),
        )
        .child(setting_row(palette, "聚焦材质", choices(true)).divided(true))
        .child(setting_row(palette, "失焦材质", choices(false)).divided(true))
        .child(effect!("聚焦不透明度", 20., 100., 1., "%", active))
        .child(effect!("失焦不透明度", 20., 100., 1., "%", inactive))
        .child(effect!("失焦暗化", 0., 80., 1., "%", dim))
        .child(when(
            move || index.get() == rules::Scope::Global,
            move || {
                setting_row(
                    palette,
                    "标题栏兼容模式",
                    switch(
                        palette,
                        || "标题栏兼容模式".into(),
                        move || draft.with(|c| c.effects.caption_compat.is_enabled()),
                        || false,
                        move |v| {
                            draft.update(|c| {
                                c.effects.caption_compat = if v {
                                    CaptionCompat::Auto
                                } else {
                                    CaptionCompat::Off
                                };
                            })
                        },
                    )
                    .test_id("caption-compat"),
                )
                .help("开启后仅对资源管理器、记事本及 WinUI 等扩展标题栏应用使用系统圆角，其他应用保持自定义圆角。")
                .divided(true)
            },
        ))
        .child(when(
            move || index.get() != rules::Scope::Global,
            move || {
                let choice = |id, label, value| {
                    layout::choice(
                        id,
                        label,
                        move || {
                            draft.with(|c| {
                                index.get().style_ref(c).and_then(|s| s.caption_compat) == value
                            })
                        },
                        move || {
                            draft.update(|c| {
                                if let Some(s) = index.get().style(c) {
                                    s.caption_compat = value;
                                }
                            })
                        },
                    )
                };
                setting_row(
                    palette,
                    "标题栏兼容模式",
                    option_group(palette)
                        .child(choice("caption-compat-inherit", "跟随全局", None))
                        .child(choice("caption-compat-on", "开启", Some(true)))
                        .child(choice("caption-compat-off", "关闭", Some(false))),
                )
                .help(move || {
                    draft.with(|c| {
                        match index.get().style_ref(c).and_then(|s| s.caption_compat) {
                            Some(true) => "强制此范围使用系统圆角并保留系统标题栏绘制。",
                            Some(false) => "强制此范围使用自定义圆角，覆盖全局标题栏兼容模式。",
                            None if index.get().values(c).1.caption_compat.is_forced() => {
                                "跟随全局：该应用将自动使用系统圆角。"
                            }
                            None if c.effects.caption_compat.is_enabled() => {
                                "跟随全局：仅扩展标题栏应用自动使用系统圆角。"
                            }
                            None => "跟随全局：当前全局兼容模式已关闭，使用自定义圆角。",
                        }
                    })
                })
                .divided(true)
            },
        ))
        .child(
            view()
                .style_when(move || scoped().caption_compat.is_forced(), |s| s.hidden())
                .child(effect!("窗口圆角", 0., 32., 1., " px", corner_radius)),
        )
        .child(effect!("过渡时长", 0., 1000., 5., " ms", animation_ms))
        .child(border_row(
            true,
            "聚焦边框",
            "border-active",
            "border-follow-active",
        ))
        .child(border_row(
            false,
            "失焦边框",
            "border-inactive",
            "border-follow-inactive",
        ));
    let layout = section("滚动平铺")
        .hidden_when(move || index.get() != rules::Scope::Global)
        .child(
            setting_row(
                palette,
                "按页排列",
                switch(
                    palette,
                    || "按页排列".into(),
                    move || draft.with(|c| c.page_columns),
                    || false,
                    move |v| draft.update(|c| c.page_columns = v),
                )
                .test_id("page-columns"),
            )
            .help("按列宽自动分页。默认列宽 50% 时，每页显示两列。")
            .divided(true),
        )
        .child(
            setting_row(
                palette,
                "锁定平铺尺寸",
                switch(
                    palette,
                    || "锁定平铺尺寸".into(),
                    move || draft.with(|c| c.lock_tiled_size),
                    || false,
                    move |on| draft.update(|c| c.lock_tiled_size = on),
                )
                .test_id("lock-tiled-size"),
            )
            .help("拖动边框后松手恢复布局。浮动窗口仍可自由缩放。")
            .divided(true),
        )
        .child(layout::centering(draft))
        .child(number!("默认列宽", 20., 100., 1., "%", column_width))
        .child(number!("窗口间距", 0., 64., 1., " px", gap));
    scroll().flex_1().min_h_0().child(
        view()
            .px_7()
            .py_6()
            .gap_6()
            .max_w(px(760.))
            .child(::ui::chrome::page_header(
                palette,
                "窗口与平铺",
                "配置材质、圆角、滚动平铺、列标签与应用规则",
            ))
            .child(rules::controls(draft, index))
            .child(preview::preview(draft, index, preview_border))
            .child(visuals)
            .child(layout)
            .child(when(
                move || index.get() == rules::Scope::Global,
                move || {
                    view()
                        .gap_6()
                        .child(tabs::settings(draft))
                        .child(layout::presets(draft))
                        .child(layout::workspaces(draft))
                        .child(layout::timing(draft))
                },
            ))
            .child(when(
                move || {
                    draft.with(|c| index.get().style_ref(c).is_some() && !index.get().values(c).0)
                },
                move || layout::opening(draft, index),
            )),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::{Center, Placement, TabMode, WorkspaceLayout};
    use std::{path::PathBuf, sync::OnceLock, time::Duration};

    static PATH: OnceLock<PathBuf> = OnceLock::new();

    #[component]
    fn RulesHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(|| crate::editor(PATH.get().unwrap().clone()))
            .into_element()
    }

    #[test]
    fn edit_layout_and_opening_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.toml");
        PATH.set(path.clone()).unwrap();
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<RulesHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(2600.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:center-overflow", wait).unwrap();
        for selector in [
            "id:center-overflow",
            "id:center-single",
            "id:preset-add",
            "id:preset-earlier",
            "id:dynamic-workspaces",
            "id:workspace-layout-paged",
            "id:workspace-layout-inherit",
            "id:workspace-layout-scroll",
            "id:workspace-layout-adaptive",
            "id:scroll-timing",
            "id:resize-timing",
            "id:focus-timing",
        ] {
            app.press(selector).unwrap();
        }
        app.type_text("id:workspace-name", "Editing").unwrap();
        app.press("id:tabs-preview-one").unwrap();
        app.wait_for_within("编辑器 · 标签已隐藏", wait).unwrap();
        app.press("id:tabs-hide-single").unwrap();
        app.wait_for_gone("编辑器 · 标签已隐藏", wait).unwrap();
        app.press("id:tabs-preview-many").unwrap();
        app.press("id:tabs-indicator").unwrap();
        app.wait_for_gone("id:tabs-icons", wait).unwrap();
        app.press("id:tabs-hidden").unwrap();
        app.wait_for_gone("id:tabs-gap", wait).unwrap();
        app.wait_for_within("编辑器 · 标签已隐藏", wait).unwrap();
        for selector in [
            "id:tabs-tabbed",
            "id:tabs-icons",
            "id:tabs-stacked",
            "id:tabs-mica",
            "id:tabs-solid",
            "id:tabs-acrylic",
        ] {
            app.press(selector).unwrap();
        }
        assert_eq!(
            Config::parse(&lattide_config::open(&path).unwrap())
                .unwrap()
                .tabs,
            lattide_config::TabSettings::default()
        );
        app.press("id:应用规则").unwrap();
        app.press("id:新增规则").unwrap();
        app.type_text("id:exe", "edit.exe").unwrap();
        app.type_text("id:rule-title", "README").unwrap();
        app.type_text("id:rule-class", "Editor").unwrap();
        for selector in [
            "id:border-inactive",
            "id:color-picker-swatch-3",
            "id:color-picker-cancel",
            "id:border-active",
            "id:color-picker-swatch-1",
            "id:color-picker-confirm",
            "id:rule-workspace-enabled",
            "id:rule-width-enabled",
            "id:open-tab",
            "id:focus-no",
        ] {
            app.press(selector).unwrap();
        }
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&lattide_config::open(&path).unwrap()).unwrap();
        assert_eq!(c.tabs.mode, TabMode::Stacked);
        assert_eq!(c.tabs.backdrop, Backdrop::Acrylic);
        assert!(!c.tabs.hide_single && !c.tabs.icons);
        assert_eq!(c.center, Center::OnOverflow);
        assert!(c.center_single && c.dynamic_workspaces);
        assert_eq!(c.workspace_names[0], "Editing");
        assert_eq!(c.workspace_layout(0), WorkspaceLayout::Adaptive);
        assert_eq!(c.workspace_layout(1), WorkspaceLayout::Scroll);
        assert_eq!(c.width_presets, [33, 50, 67, 20, 100]);
        assert_eq!(
            [c.scroll_ms, c.resize_ms, c.focus_ms],
            [Some(c.effects.animation_ms); 3]
        );
        let style = &c.rules.last().unwrap().style;
        assert_eq!(style.inactive_border, None);
        assert_eq!(style.active_border.as_deref(), Some("#60A5FA"));
        assert_ne!(c.effects.active_border, "#60A5FA");
        let r = c.resolve_window("edit.exe", "README.md", "Editor");
        assert_eq!(
            (r.workspace, r.placement, r.focus_on_open),
            (Some(0), Placement::Tab, Some(false))
        );
        assert_eq!(
            c.rules.last().unwrap().style.column_width,
            Some(c.column_width)
        );
        assert_eq!(
            c.resolve_window("edit.exe", "unrelated", "Editor")
                .workspace,
            None
        );
    }
}
