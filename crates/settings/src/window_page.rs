pub(crate) mod layout;
mod tabs;
mod workspaces;
use crate::{preview, rules, ui::*};
use lattide_config::{Backdrop, CaptionCompat, Config};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum LayoutTab {
    Tiling,
    Widths,
    Workspaces,
    Tabs,
}

pub fn layout_page(draft: Signal<Config>) -> impl IntoElement {
    use LayoutTab::*;
    let active = signal(Tiling);
    let spaces = workspaces::Workspaces::new(draft);
    settings_frame()
        .child(settings_header(
            "布局",
            active,
            [
                (Tiling, "layout-tiling", "平铺"),
                (Widths, "layout-widths", "列宽"),
                (Workspaces, "layout-workspaces", "工作区"),
                (Tabs, "layout-tabs", "列标签"),
            ],
        ))
        .child(dynamic(move || {
            let tab = active.get();
            untracked(|| {
                settings_scroll(match tab {
                    Tiling => tiling(draft).into_element(),
                    Widths => view()
                        .gap_4()
                        .child(section("新窗口").child(numeric_row_named(
                            palette,
                            "column-width",
                            "默认列宽",
                            (20., 100., 1.),
                            "%",
                            move || draft.with(|c| c.column_width as f64),
                            move |n| draft.update(|c| c.column_width = n as u8),
                        )))
                        .child(layout::presets(draft))
                        .into_element(),
                    Workspaces => return spaces.page().into_element(),
                    Tabs => tabs::settings(draft).into_element(),
                })
                .into_element()
            })
        }))
}

fn tiling(draft: Signal<Config>) -> impl IntoElement {
    section("滚动平铺")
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
        .child(numeric_row_named(
            palette,
            "window-gap",
            "窗口间距",
            (0., 64., 1.),
            " px",
            move || draft.with(|c| c.gap as f64),
            move |n| draft.update(|c| c.gap = n as i32),
        ))
}

#[derive(Clone, Copy, PartialEq)]
enum Visual {
    Material,
    Frame,
    Animation,
    Overrides,
}

pub fn effects_page(draft: Signal<Config>) -> impl IntoElement {
    use Visual::*;
    let global = rules::Scope::Global;
    settings_page(
        "窗口",
        signal(Material),
        [
            (Material, "window-material", "材质"),
            (Frame, "window-frame", "边框与圆角"),
            (Animation, "window-animation", "动画"),
        ],
        move |part| visuals(draft, global, part).into_element(),
    )
}

pub fn overrides(draft: Signal<Config>, index: rules::Scope) -> impl IntoElement {
    visuals(draft, index, Visual::Overrides)
}

fn visuals(draft: Signal<Config>, index: rules::Scope, part: Visual) -> impl IntoElement {
    let scoped = move || draft.with(|c| index.values(c).1);
    macro_rules! assign {
        ($key:ident,$v:expr) => {
            draft.update(|c| {
                if index != rules::Scope::Global {
                    if let Some(r) = index.style(c) {
                        r.$key = Some($v);
                    }
                } else {
                    c.effects.$key = $v
                }
            })
        };
    }
    macro_rules! effect {
        ($id:literal,$label:literal,$lo:literal,$hi:literal,$step:literal,$unit:literal,$key:ident) => {
            numeric_row_named(
                palette,
                $id,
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
                (true, Backdrop::Off) => "material-active-off",
                (true, Backdrop::Mica) => "material-active-mica",
                (true, Backdrop::Acrylic) => "material-active-acrylic",
                (false, Backdrop::Off) => "material-inactive-off",
                (false, Backdrop::Mica) => "material-inactive-mica",
                (false, Backdrop::Acrylic) => "material-inactive-acrylic",
            };
            option_button_named(
                palette,
                id,
                name,
                format!("{}材质，{name}", if focused { "聚焦" } else { "失焦" }),
                move || scoped().material(focused) == b,
                move || {
                    draft.update(|c| {
                        let (active, inactive) = if index == rules::Scope::Global {
                            (
                                &mut c.effects.active_backdrop,
                                &mut c.effects.inactive_backdrop,
                            )
                        } else if let Some(r) = index.style(c) {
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
    let preview_border = signal(None);
    let labels = color_labels();
    let border = move |focused: bool, color: String| {
        if index == rules::Scope::Global {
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
                        index == rules::Scope::Global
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
        .stack_when_narrow()
        .divided(true)
    };
    let surface = move || {
        let enabled = switch(
            palette,
            || "启用效果".into(),
            move || scoped().enabled,
            || false,
            move |v| assign!(enabled, v),
        )
        .test_id("effects");
        section("材质与透明度")
            .child(
                setting_row(palette, "启用效果", enabled)
                    .help("关闭后仍可平铺窗口")
                    .divided(true),
            )
            .child(
                setting_row(palette, "聚焦材质", choices(true))
                    .stack_when_narrow()
                    .divided(true),
            )
            .child(
                setting_row(palette, "失焦材质", choices(false))
                    .stack_when_narrow()
                    .divided(true),
            )
            .child(effect!(
                "opacity-active",
                "聚焦不透明度",
                20.,
                100.,
                1.,
                "%",
                active
            ))
            .child(effect!(
                "opacity-inactive",
                "失焦不透明度",
                20.,
                100.,
                1.,
                "%",
                inactive
            ))
            .child(effect!("dim-inactive", "失焦暗化", 0., 80., 1., "%", dim))
    };
    let frame = move || {
        section("边框与圆角")
            .child(when(
                move || index == rules::Scope::Global,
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
                    .help("为资源管理器、记事本等使用扩展标题栏的应用保留系统圆角")
                    .divided(true)
                },
            ))
            .child(when(
                move || index != rules::Scope::Global,
                move || {
                    let choice = |id, label, value| {
                        layout::choice(
                            id,
                            label,
                            move || {
                                draft.with(|c| {
                                    index.style_ref(c).and_then(|s| s.caption_compat) == value
                                })
                            },
                            move || {
                                draft.update(|c| {
                                    if let Some(s) = index.style(c) {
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
                    .stack_when_narrow()
                    .help(move || {
                        draft.with(
                            |c| match index.style_ref(c).and_then(|s| s.caption_compat) {
                                Some(true) => "强制此范围使用系统圆角并保留系统标题栏绘制。",
                                Some(false) => "强制此范围使用自定义圆角，覆盖全局标题栏兼容模式。",
                                None if index.values(c).1.caption_compat.is_forced() => {
                                    "跟随全局：该应用将自动使用系统圆角。"
                                }
                                None if c.effects.caption_compat.is_enabled() => {
                                    "跟随全局：仅扩展标题栏应用自动使用系统圆角。"
                                }
                                None => "跟随全局：当前全局兼容模式已关闭，使用自定义圆角。",
                            },
                        )
                    })
                    .divided(true)
                },
            ))
            .child(
                view()
                    .style_when(move || scoped().caption_compat.is_forced(), |s| s.hidden())
                    .child(effect!(
                        "corner-radius",
                        "窗口圆角",
                        0.,
                        32.,
                        1.,
                        " px",
                        corner_radius
                    )),
            )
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
            ))
    };
    let duration = move || {
        section("默认过渡时长").child(
            view()
                .px(::ui::scale::field_gap)
                .pb(::ui::scale::gap)
                .child(
                    ::ui::setting::NumericField::new(
                        "animation-ms",
                        "默认过渡时长",
                        (0., 1000., 5.),
                        " ms",
                    )
                    .render(
                        palette,
                        move || scoped().animation_ms as f64,
                        move |n| assign!(animation_ms, n as u16),
                    ),
                ),
        )
    };
    let form = view().gap_4();
    let with_preview = || form.child(preview::preview(draft, index, preview_border));
    match part {
        Visual::Animation => view()
            .gap_4()
            .child(
                setting_row(palette, "窗口动效", motion_switch(draft, "window-motion"))
                    .help("开启后遵循系统动画设置。"),
            )
            .child(duration())
            .child(layout::timing(draft)),
        Visual::Material => with_preview().child(surface()),
        Visual::Frame => with_preview().child(frame()),
        Visual::Overrides => with_preview()
            .child(surface())
            .child(frame())
            .child(duration()),
    }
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

    #[component]
    fn PresetsHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("widths")
            .content(|| layout::presets(signal(Config::parse(lattide_config::DEFAULT).unwrap())))
            .into_element()
    }

    #[test]
    fn width_presets_stage_validate_reorder_and_keep_one() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<PresetsHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(440.), px(700.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let replace = |app: &mut nsh_testing::Headless, s: &str| {
            app.type_text("id:preset-input", "").unwrap();
            app.press_key("ctrl+a").unwrap();
            app.type_text("id:preset-input", s).unwrap();
        };
        app.wait_for("id:preset-edit-0 >> text:33%").unwrap();
        assert!(!app.screen().enabled("id:preset-up-0").unwrap());
        assert!(!app.screen().enabled("id:preset-down-3").unwrap());
        app.press("id:preset-add").unwrap();
        app.press("id:preset-cancel").unwrap();
        assert!(!app.shows("id:preset-edit-4"));
        app.press("id:preset-edit-0").unwrap();
        for bad in ["19", "101", "50", "x"] {
            replace(&mut app, bad);
            assert!(!app.screen().enabled("id:preset-confirm").unwrap());
        }
        replace(&mut app, "45");
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:preset-dialog", Duration::from_secs(2))
            .unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("id:preset-input").unwrap();
        assert_eq!(
            app.screen().input_text("id:preset-input").unwrap(),
            Some("33")
        );
        replace(&mut app, "45");
        app.press("id:preset-confirm").unwrap();
        app.press("id:preset-down-0").unwrap();
        app.wait_for("id:preset-edit-1 >> text:45%").unwrap();
        for i in (1..4).rev() {
            app.press(&format!("id:preset-remove-{i}")).unwrap();
        }
        app.wait_for("id:preset-edit-0 >> text:50%").unwrap();
        assert!(!app.screen().enabled("id:preset-remove-0").unwrap());
    }

    #[test]
    fn edit_layout_and_opening_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.toml");
        PATH.set(path.clone()).unwrap();
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<RulesHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(900.), px(2600.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:center-overflow", wait).unwrap();
        for selector in [
            "id:center-overflow",
            "id:center-single",
            "id:layout-widths",
            "id:preset-add",
            "id:preset-confirm",
            "id:preset-up-4",
            "id:layout-workspaces",
            "id:dynamic-workspaces",
            "id:workspace-edit-0",
            "id:workspace-layout",
            "id:workspace-layout-paged",
            "id:workspace-layout",
            "id:workspace-layout-inherit",
            "id:workspace-layout",
            "id:workspace-layout-scroll",
            "id:workspace-layout",
            "id:workspace-layout-adaptive",
        ] {
            app.press(selector).unwrap();
        }
        app.type_text("id:workspace-name", "Editing").unwrap();
        app.press("id:workspace-confirm").unwrap();
        for selector in [
            "id:nav-windows",
            "id:window-animation",
            "id:scroll-timing",
            "id:resize-timing",
            "id:focus-timing",
        ] {
            app.press(selector).unwrap();
        }
        app.press("id:nav-layout").unwrap();
        app.press("id:layout-tabs").unwrap();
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
        app.press("id:nav-rules").unwrap();
        app.press("id:rule-add").unwrap();
        app.type_text("id:exe", "edit.exe").unwrap();
        app.type_text("id:rule-title", "README").unwrap();
        app.type_text("id:rule-class", "Editor").unwrap();
        for selector in [
            "id:rule-effects",
            "id:border-inactive",
            "id:color-picker-swatch-3",
            "id:color-picker-cancel",
            "id:border-active",
            "id:color-picker-swatch-1",
            "id:color-picker-confirm",
            "id:rule-match",
            "id:rule-workspace-enabled",
            "id:rule-width-enabled",
            "id:open-tab",
            "id:focus-no",
            "id:rule-confirm",
        ] {
            app.press(selector).unwrap();
        }
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&lattide_config::open(&path).unwrap()).unwrap();
        app.wait_for("标题含「README」 · 类名 Editor").unwrap();
        app.wait_for(&format!(
            "工作区 1 · 列宽 {}% · 标签页 · 后台打开 · 自定义效果",
            c.column_width
        ))
        .unwrap();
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
