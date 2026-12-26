mod parameters;
use super::*;
use Widget::*;
use lattide_config::{Widget, WidgetStyle, Zone};
use lattide_desktop_shell::{WidgetSkin, bar_palette};

fn labels(c: &Config, w: Widget) -> (SharedString, SharedString) {
    let (label, id) = match w {
        Launcher => ("启动器", "bar-launcher"),
        Workspaces => ("工作区", "bar-workspaces"),
        Title => ("窗口标题", "bar-title"),
        Media => ("媒体", "bar-media"),
        Center => ("控制中心", "bar-center"),
        Volume => ("音量", "bar-volume"),
        Clock => ("时钟", "bar-clock"),
        Cpu => ("CPU", "bar-cpu"),
        Memory => ("内存", "bar-memory"),
        Build => ("构建状态", "bar-build"),
        Custom(id) => {
            return (
                c.custom(id)
                    .map(|w| w.name.clone())
                    .unwrap_or_default()
                    .into(),
                format!("bar-custom-{}", id.as_str()).into(),
            );
        }
    };
    (label.into(), id.into())
}

pub(super) fn name(c: &Config, w: Widget) -> SharedString {
    labels(c, w).0
}
fn describe(draft: Signal<Config>, w: Widget) -> (SharedString, SharedString) {
    draft.with(|c| labels(c, w))
}

fn lanes(c: &Config) -> [Vec<Widget>; 4] {
    let zones = c.bar_zones();
    let hidden = Widget::ALL
        .into_iter()
        .chain(c.custom_widgets.iter().map(|item| Custom(item.id)))
        .filter(|w| !zones.iter().any(|z| z.contains(w)))
        .collect();
    let [left, middle, right] = zones;
    [left, middle, right, hidden]
}

pub(super) fn sample(
    draft: Signal<Config>,
    widget: impl Fn() -> Widget + Copy + 'static,
    preview: impl Fn() -> Option<(bool, u32)> + Copy + 'static,
) -> impl IntoElement {
    let underline = move || {
        draft.with(|c|matches!(c.builtin_value(Workspaces,"indicator"),Some(lattide_config::WidgetValue::Text(mode)) if mode=="下划线"))
    };
    let skin = move || draft.with(|c| WidgetSkin::new(c, widget(), 36));
    let colors = move || draft.with(|c| bar_palette(c.appearance()));
    let rgb = |v| AdaptiveColor::rgb(v, v);
    let color = move |fg| {
        preview()
            .filter(|(text, _)| *text == fg)
            .map(|(_, rgb)| rgb)
            .or_else(|| {
                if fg {
                    skin().foreground
                } else {
                    skin().background
                }
            })
    };
    view()
        .style_when(
            move || matches!(widget(), Custom(_)),
            move |s| {
                s.w(move || {
                    px(match widget() {
                        Custom(id) => draft.with(|c| c.custom(id).map_or(0., |w| w.width as f32)),
                        _ => 0.,
                    })
                })
            },
        )
        .mx(move || px(skin().gap as f32))
        .overflow_hidden()
        .h(px(32.))
        .px(px(5.))
        .min_w_0()
        .flex_row()
        .flex_shrink(1.)
        .items_center()
        .justify_center()
        .rounded(move || px(skin().radius as f32))
        .bg(move || rgb(color(false).unwrap_or(colors().base)))
        .child(when(
            move || widget() == Workspaces,
            move || {
                view()
                    .min_w(px(22.))
                    .px_1()
                    .flex_shrink_0()
                    .h(px(26.))
                    .justify_center()
                    .items_center()
                    .rounded(move || px(skin().radius as f32))
                    .style_when(
                        move || !underline(),
                        move |s| s.bg(move || rgb(colors().accent)),
                    )
                    .style_when(underline, move |s| {
                        s.border_b_1().border_color(move || rgb(colors().accent))
                    })
                    .child(
                        text(move || {
                            draft.with(|c| {
                                if matches!(
                                    c.builtin_value(Workspaces, "showNames"),
                                    Some(lattide_config::WidgetValue::Bool(true))
                                ) && !c.workspace_names[0].is_empty()
                                {
                                    c.workspace_names[0].clone()
                                } else {
                                    "1".to_owned()
                                }
                            })
                        })
                        .text_size(scaled_text(13.))
                        .text_color(move || {
                            rgb(if underline() {
                                colors().accent
                            } else {
                                colors().base
                            })
                        }),
                    )
            },
        ))
        .child(
            text(move || {
                draft.with(|c| match widget() {
                    Custom(id) => c
                        .custom(id)
                        .map(|item| {
                            lattide_desktop_shell::widget::Data::sample_for(item)
                                .format(&item.label)
                        })
                        .unwrap_or_default(),
                    w => lattide_desktop_shell::widget::builtin_sample(c, w),
                })
            })
            .min_w_0()
            .flex_shrink(1.)
            .truncate()
            .text_size(scaled_text(13.))
            .text_color(move || {
                rgb(color(true).unwrap_or_else(|| match widget() {
                    Launcher | Center => colors().accent,
                    _ => colors().text,
                }))
            }),
        )
}

pub(super) fn preview(draft: Signal<Config>) -> impl IntoElement {
    // Wide arrangements keep their configured widths. Constrain only the
    // viewport so a large custom widget does not squeeze the clock or title.
    let width = signal(0.);
    let mut row = view()
        .flex_row()
        .items_center()
        .min_w(move || px(width.get()))
        .justify_between()
        .gap_2();
    for i in 0..3 {
        row = row.child(
            view()
                .flex_row()
                .flex_shrink_0()
                .gap_1()
                .items_center()
                .child(each(
                    move || draft.with(|c| c.bar_zones()[i].clone()),
                    |w| *w,
                    move |item, _| sample(draft, move || item.get(), || None),
                )),
        );
    }
    view()
        .w_full()
        .h(px(32.))
        .on_layout(move |b: &Bounds<Points>| {
            if width.get_untracked() != b.size.width.0 {
                width.set(b.size.width.0)
            }
        })
        .child(scroll().horizontal().size_full().child(row))
}

pub(super) fn editor(
    draft: Signal<Config>,
    selected: Signal<Widget>,
    active: Signal<BarTab>,
) -> impl IntoElement {
    let arrangement = move || draft.with(lanes);
    let location = move || {
        arrangement()
            .into_iter()
            .enumerate()
            .find_map(|(lane, items)| {
                items
                    .iter()
                    .position(|w| *w == selected.get())
                    .map(|i| (lane, i, items.len()))
            })
            .unwrap_or((3, 0, 0))
    };
    let place = move |w, lane: usize, index| {
        draft.update(|c| c.place_widget(w, Zone::ALL.get(lane).copied(), index))
    };
    let zone = move |lane, id, label| {
        option_button(
            palette,
            id,
            label,
            move || location().0 == lane,
            move || {
                if location().0 != lane {
                    place(selected.get(), lane, usize::MAX);
                }
            },
        )
    };
    let step = move |by: isize| {
        let (lane, index, count) = location();
        if lane < 3
            && let Some(next) = index.checked_add_signed(by).filter(|&i| i < count)
        {
            place(selected.get(), lane, next);
        }
    };
    let style = move || {
        draft.with(|c| {
            c.widget_styles
                .get(&selected.get())
                .cloned()
                .unwrap_or_default()
        })
    };
    let update = move |edit: &dyn Fn(&mut WidgetStyle)| {
        draft.update(|c| {
            let key = selected.get();
            let style = c.widget_styles.entry(key).or_default();
            edit(style);
            if *style == WidgetStyle::default() {
                c.widget_styles.remove(&key);
            }
        })
    };
    let preview_color = signal(None);
    let picker = move |fg, id, label| {
        let value = move || {
            let custom = if fg {
                style().foreground
            } else {
                style().background
            };
            custom.unwrap_or_else(|| {
                let p = draft.with(|c| bar_palette(c.appearance()));
                let rgb = if !fg {
                    p.base
                } else if matches!(selected.get(), Launcher | Center) {
                    p.accent
                } else {
                    p.text
                };
                format!("#{rgb:06X}")
            })
        };
        setting_row(
            palette,
            label,
            ::ui::picker::color_button(
                palette,
                id,
                label,
                color_labels(),
                value,
                move |color| preview_color.set(color.map(|v| (fg, v))),
                move |color| {
                    update(&|s| {
                        if fg {
                            s.foreground = Some(color.clone())
                        } else {
                            s.background = Some(color.clone())
                        }
                    })
                },
            ),
        )
        .divided(true)
    };
    let controls = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(when(
            move || location().0 < 3 && location().1 > 0,
            move || {
                labelled_button(
                    "左移",
                    "widget-earlier",
                    "在当前区左移",
                    || false,
                    move || step(-1),
                )
            },
        ))
        .child(when(
            move || {
                let (lane, i, n) = location();
                lane < 3 && i + 1 < n
            },
            move || {
                labelled_button(
                    "右移",
                    "widget-later",
                    "在当前区右移",
                    || false,
                    move || step(1),
                )
            },
        ));
    let board = ::ui::arrange::named_board(
        palette,
        ["左区", "中区", "右区", "已隐藏"],
        arrangement,
        move |w| describe(draft, w),
        selected,
        move |w, p| place(w, p.lane, p.index),
    );
    let arrange = section("顶栏编排")
        .trailing(::ui::icon::action(
            palette,
            "widget-library",
            "添加组件",
            ::ui::icon::Lucide::Plus,
            move || active.set(BarTab::Library),
        ))
        .description(move || {
            if draft.with(|c| c.bar) {
                "拖动调整顺序，或选中组件后指定位置。"
            } else {
                "状态栏已关闭。可先编排，在「外观」中开启。"
            }
        })
        .child(view().px_4().child(board))
        .child(
            view()
                .mx_5()
                .mb_3()
                .h(px(36.))
                .rounded_lg()
                .overflow_hidden()
                .justify_center()
                .px_2()
                .bg(move || {
                    let base = draft.with(|c| bar_palette(c.appearance())).base;
                    AdaptiveColor::rgb(base, base)
                })
                .child(preview(draft)),
        );
    let custom = move || matches!(selected.get(), Custom(_));
    let gap = move || {
        ::ui::setting::numeric_row_named(
            palette,
            "widget-gap",
            "两侧间距",
            (0., 16., 1.),
            " px",
            move || style().gap as f64,
            move |v| update(&|s| s.gap = v as u8),
        )
    };
    let selected_info = section_card(palette, move || {
        let widget = selected.get();
        let name = describe(draft, widget).0;
        if matches!(widget, Custom(_)) {
            name.to_string()
        } else {
            format!("{name} · 内置")
        }
    })
    .description(move || draft.with(|c| super::custom::summary(c, selected.get())))
    .trailing(dynamic(move || match selected.get() {
        Custom(_) => labelled_button(
            "编辑内容",
            "widget-edit",
            "编辑组件内容",
            || false,
            move || active.set(BarTab::Details),
        )
        .into_element(),
        Volume | Clock => labelled_button(
            "面板设置",
            "widget-panels",
            "打开面板设置",
            || false,
            move || active.set(BarTab::Panels),
        )
        .into_element(),
        _ => view().into_element(),
    }))
    .child(
        setting_row(
            palette,
            "放置区域",
            option_group(palette)
                .child(zone(0, "widget-left", "左区"))
                .child(zone(1, "widget-middle", "中区"))
                .child(zone(2, "widget-right", "右区"))
                .child(zone(3, "widget-hide", "隐藏")),
        )
        .divided(true),
    )
    .child(
        setting_row(palette, "区内顺序", controls)
            .help(move || {
                let (lane, i, count) = location();
                if lane == 3 {
                    "已隐藏，样式和设置仍保留".into()
                } else {
                    format!("第 {} 个，共 {} 个", i + 1, count)
                }
            })
            .divided(true),
    )
    .child(when(custom, gap))
    .child(when(
        move || selected.get() == Title,
        move || title_actions(draft),
    ));
    let appearance = when(
        move || !custom(),
        move || {
            let preview = view()
                .max_w(px(244.))
                .overflow_hidden()
                .h(px(42.))
                .min_w_0()
                .flex_row()
                .items_center()
                .px_3()
                .rounded_lg()
                .bg(move || {
                    let v = draft.with(|c| bar_palette(c.appearance())).base;
                    AdaptiveColor::rgb(v, v)
                })
                .child(sample(
                    draft,
                    move || selected.get(),
                    move || preview_color.get(),
                ));
            section("组件样式")
                .description(move || {
                    format!(
                        "{} · 设置背景色后可见圆角",
                        describe(draft, selected.get()).0
                    )
                })
                .trailing(preview)
                .child(gap())
                .child(::ui::setting::numeric_row_named(
                    palette,
                    "widget-radius",
                    "背景圆角",
                    (0., 18., 1.),
                    " px",
                    move || style().radius as f64,
                    move |v| update(&|s| s.radius = v as u8),
                ))
                .child(picker(true, "widget-foreground", "文字颜色"))
                .child(picker(false, "widget-background", "背景颜色"))
                .child(
                    setting_row(
                        palette,
                        "默认样式",
                        labelled_button(
                            "恢复默认",
                            "widget-reset",
                            "恢复当前组件默认样式",
                            || false,
                            move || {
                                draft.update(|c| {
                                    c.widget_styles.remove(&selected.get());
                                })
                            },
                        ),
                    )
                    .help("清除当前组件的颜色、间距和圆角")
                    .divided(true),
                )
        },
    );
    let preview = super::widget_preview::card(draft, selected);
    view()
        .gap_4()
        .child(arrange)
        .child(selected_info)
        .child(parameters::card(draft, selected))
        .child(preview)
        .child(appearance)
}

fn title_actions(draft: Signal<Config>) -> impl IntoElement {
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
    view().child(
        setting_row(
            palette,
            "点击窗口标题",
            option_group(palette)
                .child(title_option(
                    TitleAction::Switcher,
                    "title-switcher",
                    "弹窗",
                ))
                .child(title_option(TitleAction::Sidebar, "title-sidebar", "侧栏"))
                .child(title_option(
                    TitleAction::Overview,
                    "title-overview",
                    "概览",
                )),
        )
        .help("弹窗和侧栏显示当前工作区，概览显示全部工作区")
        .divided(true),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("editor")
            .content(|| {
                let draft = signal(Config::parse(lattide_config::DEFAULT).unwrap());
                view()
                    .child(text(move || draft.with(|c| format!("{:?}", c.bar_zones()))))
                    .child(editor(draft, signal(Clock), signal(BarTab::Layout)))
            })
            .into_element()
    }
    #[test]
    fn preview_can_place_and_hide_the_build_sample() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(632.), px(1150.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(3);
        app.wait_for_within("id:bar-build", wait).unwrap();
        app.press("id:bar-build").unwrap();
        app.press("id:widget-right").unwrap();
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title], [Media, Center, Clock, Build]]",
            wait,
        )
        .unwrap();
        app.wait_for_within("构建通过", wait).unwrap();
        app.press("id:widget-hide").unwrap();
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title], [Media, Center, Clock]]",
            wait,
        )
        .unwrap();
    }
    #[test]
    fn drag_drop_and_cancel() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(632.), px(1150.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(1);
        app.wait_for_within("id:bar-clock", wait).unwrap();
        let drag = |app: &mut nsh_testing::Headless, x, y| {
            app.drag("id:bar-clock", Point::new(px(x), px(y)), Default::default())
                .unwrap()
        };
        drag(&mut app, -150., -96.);
        let moved = "[[Launcher, Workspaces], [Clock, Title], [Media, Center]]";
        app.wait_for_within(moved, wait).unwrap();
        drag(&mut app, -320., 0.);
        app.wait_for_within(moved, wait).unwrap();
        drag(&mut app, 0., 52.);
        app.wait_for_within(
            "[[Launcher, Workspaces], [Title, Clock], [Media, Center]]",
            wait,
        )
        .unwrap();
    }
}
