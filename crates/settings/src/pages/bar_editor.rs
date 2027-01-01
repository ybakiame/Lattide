mod parameters;
use super::*;
use Widget::*;
use lattide_config::{Widget, WidgetStyle, Zone};
use lattide_desktop_shell::{WidgetSkin, bar_palette};

// Fixed slots belong to the form. Neither search results nor user-chosen
// package IDs, names or positions on the board determine AutomationIds.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Controls {
    board: &'static str,
    pub library: &'static str,
    pub edit: Option<&'static str>,
}

macro_rules! custom_controls {
    ($($slot:literal),*) => { [$(Controls {
        board: concat!("bar-custom-", $slot),
        library: concat!("library-custom-", $slot),
        edit: Some(concat!("library-edit-", $slot)),
    }),*] };
}

const CUSTOM: [Controls; lattide_config::MAX_WIDGETS] = custom_controls!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31
);

pub(super) fn controls(c: &Config, w: Widget) -> Controls {
    let (board, library) = match w {
        Launcher => ("bar-launcher", "library-launcher"),
        Workspaces => ("bar-workspaces", "library-workspaces"),
        Title => ("bar-title", "library-title"),
        Media => ("bar-media", "library-media"),
        Center => ("bar-center", "library-center"),
        Volume => ("bar-volume", "library-volume"),
        Clock => ("bar-clock", "library-clock"),
        Cpu => ("bar-cpu", "library-cpu"),
        Memory => ("bar-memory", "library-memory"),
        Build => ("bar-build", "library-build"),
        Custom(id) => {
            return c
                .custom_widgets
                .iter()
                .position(|item| item.id == id)
                .map(|i| CUSTOM[i])
                .unwrap_or(CUSTOM[0]);
        }
    };
    Controls {
        board,
        library,
        edit: None,
    }
}

pub(super) fn name(c: &Config, w: Widget) -> SharedString {
    match w {
        Launcher => "启动器",
        Workspaces => "工作区",
        Title => "窗口标题",
        Media => "媒体",
        Center => "控制中心",
        Volume => "音量",
        Clock => "时钟",
        Cpu => "CPU",
        Memory => "内存",
        Build => "构建状态",
        Custom(id) => {
            return c
                .custom(id)
                .map(|w| w.name.clone())
                .unwrap_or_default()
                .into();
        }
    }
    .into()
}

/// A TSX view requires an explicit preview. Identify its local instance in
/// static layouts instead of expanding the template label of a plain widget.
pub(super) fn preview_name(c: &Config, widget: Widget) -> String {
    let label = name(c, widget);
    if let Custom(id) = widget
        && c.custom_widgets
            .iter()
            .filter(|w| w.name == label.as_str())
            .nth(1)
            .is_some()
    {
        return format!("{label} · {}", id.as_str());
    }
    label.to_string()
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
        .child(when(
            move || {
                widget() == Launcher
                    && draft.with(|c| {
                        lattide_desktop_shell::widget::builtin_sample(c, Launcher).is_empty()
                    })
            },
            move || {
                view()
                    .text_color(move || rgb(color(true).unwrap_or(colors().accent)))
                    .child(brand_icon(lattide_desktop_shell::LAUNCHER_MARK, 24.))
            },
        ))
        .child(
            text(move || {
                draft.with(|c| match widget() {
                    Custom(id) => c
                        .custom(id)
                        .map(|item| {
                            if item.extension.is_some() {
                                preview_name(c, Custom(id))
                            } else {
                                lattide_desktop_shell::widget::Data::sample_for(item)
                                    .format(&item.label)
                            }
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
    history: crate::SettingsHistory,
    open_panels: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let state = Board {
        draft,
        selected,
        history,
        menu: signal(None),
        trigger: stored(None),
        open: signal(false),
    };
    let arrangement = move || draft.with(lanes);
    // A reload can reassign form slots. Movement inside the board must keep
    // the existing drag target and focus.
    let instances =
        computed(move || draft.with(|c| c.custom_widgets.iter().map(|w| w.id).collect::<Vec<_>>()));
    let board = dynamic(move || {
        instances.get();
        untracked(|| {
            ::ui::arrange::interactive_board(
                palette,
                ["左区", "中区", "右区", "已隐藏"],
                arrangement,
                move |w| draft.with(|c| (name(c, w), controls(c, w).board.into())),
                selected,
                move |w, p| state.place(w, p.lane, p.index),
                move |w, chip| {
                    // A move across lanes remounts the chip. Remember its new
                    // focus target while the modal still owns the keyboard.
                    let reference = element_ref();
                    effect(move || {
                        if selected.get() == w {
                            state.trigger.replace(Some(reference));
                        }
                    });
                    let chip = chip.focus_ref(reference).on_press(move || state.show(w));
                    state.context(w, chip, open_panels).into_element()
                },
            )
        })
    });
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
                "拖动调整位置，点击打开设置，右键或 Shift+F10 查看操作。"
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

    view()
        .gap_3()
        .child(arrange)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_end()
                .gap_2()
                .child(
                    view().flex_1().min_w_0().items_end().child(
                        text(move || draft.with(|c| name(c, selected.get())))
                            .truncate()
                            .text_size(scaled_text(14.))
                            .text_color(move || palette().muted),
                    ),
                )
                .child(labelled_button(
                    "更多操作",
                    "widget-menu",
                    "所选组件的操作菜单",
                    || false,
                    move || state.menu.set(Some(selected.get())),
                )),
        )
        .child(when(
            move || state.open.get(),
            move || state.dialog(open_panels),
        ))
}

#[derive(Clone, Copy)]
struct Board {
    draft: Signal<Config>,
    selected: Signal<Widget>,
    history: crate::SettingsHistory,
    menu: Signal<Option<Widget>>,
    trigger: Stored<Option<ElementRef>>,
    open: Signal<bool>,
}

impl Board {
    fn location(self, w: Widget) -> (usize, usize, usize) {
        self.draft
            .with(lanes)
            .into_iter()
            .enumerate()
            .find_map(|(lane, items)| {
                items
                    .iter()
                    .position(|v| *v == w)
                    .map(|i| (lane, i, items.len()))
            })
            .unwrap_or((3, 0, 0))
    }
    fn place(self, w: Widget, lane: usize, index: usize) {
        self.draft
            .update(|c| c.place_widget(w, Zone::ALL.get(lane).copied(), index))
    }
    fn move_to(self, w: Widget, lane: usize) {
        if self.location(w).0 != lane {
            self.place(w, lane, usize::MAX);
        }
    }
    fn shift(self, w: Widget, by: isize) {
        let (lane, i, n) = self.location(w);
        if lane < 3
            && let Some(next) = i.checked_add_signed(by).filter(|&j| j < n)
        {
            self.place(w, lane, next);
        }
    }
    fn show(self, w: Widget) {
        self.selected.set(w);
        self.open.set(true);
    }
    fn context(
        self,
        w: Widget,
        trigger: impl IntoElement,
        open_panels: impl Fn() + Copy + 'static,
    ) -> impl IntoElement {
        use nsh_base::ContextMenuEvents;
        let mut menu = nsh_base::context_menu()
            .open(move || Some(self.menu.get() == Some(w)))
            .on_open_change(move |event: &ContextMenuEvents| {
                if let ContextMenuEvents::OpenChange(open, _) = event {
                    if *open {
                        self.selected.set(w);
                        self.menu.set(Some(w));
                    } else if self.menu.get_untracked() == Some(w) {
                        self.menu.set(None);
                    }
                }
            })
            .margin(px(8.))
            .popup_style(move |s| {
                ::ui::chrome::popup_surface(s, palette, || px(12.).into())
                    .p_1()
                    .w(px(208.))
            })
            .trigger(trigger)
            .child(menu_action(
                "widget-menu-settings",
                "组件设置与样式…",
                || false,
                move || self.show(w),
            ));
        match w {
            Custom(id) => {
                menu = menu.child(menu_action(
                    "widget-menu-edit",
                    "编辑组件…",
                    || false,
                    move || self.history.edit_widget(id),
                ))
            }
            Clock | Volume => {
                menu = menu.child(menu_action(
                    "widget-menu-panels",
                    "面板设置…",
                    || false,
                    open_panels,
                ))
            }
            _ => {}
        }
        let divider = || {
            nsh_base::menu_separator()
                .h(px(1.))
                .my_1()
                .bg(move || palette().hairline)
        };
        menu = menu.child(divider());
        for (lane, (id, label)) in [
            ("widget-menu-left", "移至左区"),
            ("widget-menu-middle", "移至中区"),
            ("widget-menu-right", "移至右区"),
            ("widget-menu-hide", "隐藏"),
        ]
        .into_iter()
        .enumerate()
        {
            menu = menu.child(menu_action(
                id,
                label,
                move || self.location(w).0 == lane,
                move || self.move_to(w, lane),
            ));
        }
        menu.child(divider())
            .child(menu_action(
                "widget-menu-earlier",
                "左移",
                move || {
                    let (lane, i, _) = self.location(w);
                    lane == 3 || i == 0
                },
                move || self.shift(w, -1),
            ))
            .child(menu_action(
                "widget-menu-later",
                "右移",
                move || {
                    let (lane, i, n) = self.location(w);
                    lane == 3 || i + 1 >= n
                },
                move || self.shift(w, 1),
            ))
    }

    fn dialog(self, open_panels: impl Fn() + Copy + 'static) -> impl IntoElement {
        let Self {
            draft,
            selected,
            history,
            ..
        } = self;
        let close = move || {
            self.open.set(false);
            if let Some(trigger) = self.trigger.get() {
                trigger.focus();
            }
        };
        let location = move || self.location(selected.get());
        let step = move |by| self.shift(selected.get(), by);
        let zone = move |lane, id, label| {
            option_button(
                palette,
                id,
                label,
                move || location().0 == lane,
                move || self.move_to(selected.get(), lane),
            )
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
        let order = view()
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
        let title = draft.with_untracked(|c| {
            let w = selected.get_untracked();
            let kind = match w {
                Custom(id) if c.custom(id).is_some_and(|v| v.extension.is_some()) => "TSX 组件",
                Custom(_) => "自定义组件",
                _ => "内置组件",
            };
            format!("{} · {kind}", name(c, w))
        });
        let preview = move || {
            view()
                .test_id("widget-sample")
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
                ))
        };
        let selected_info = section("位置与操作")
            .description(move || draft.with(|c| super::custom::summary(c, selected.get())))
            .trailing(dynamic(move || match selected.get() {
                Custom(id) => labelled_button(
                    "编辑组件",
                    "widget-edit",
                    "编辑组件内容",
                    || false,
                    move || {
                        close();
                        history.edit_widget(id)
                    },
                )
                .into_element(),
                Volume | Clock => labelled_button(
                    "面板设置",
                    "widget-panels",
                    "打开面板设置",
                    || false,
                    move || {
                        close();
                        open_panels()
                    },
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
                .stack_when_narrow()
                .divided(true),
            )
            .child(
                setting_row(palette, "区内顺序", order)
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
                move || matches!(selected.get(), Custom(id) if draft.with(|c| c.custom(id).is_some_and(|v| v.extension.is_none()))),
                move || setting_row(palette, "顶栏预览", preview()).divided(true),
            ))
            .child(when(
                move || selected.get() == Title,
                move || title_actions(draft),
            ));
        let appearance = when(
            move || !custom(),
            move || {
                section("组件样式")
                    .description(move || {
                        format!(
                            "{} · 设置背景色后可见圆角",
                            draft.with(|c| name(c, selected.get()))
                        )
                    })
                    .trailing(preview())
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
                    .child(picker(true, "widget-foreground", "前景色"))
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

        let body = view()
            .gap_4()
            .child(selected_info)
            .child(parameters::card(draft, selected))
            .child(super::widget_preview::card(draft, selected))
            .child(appearance);
        let footer = view()
            .flex_row()
            .gap_3()
            .items_center()
            .child(
                view().flex_1().child(
                    text("保存设置后应用到桌面")
                        .text_size(scaled_text(13.5))
                        .text_color(move || palette().muted),
                ),
            )
            .child(named_button("完成", "widget-done", || true, close));
        track_dialog();
        ::ui::chrome::editor_dialog(palette, "widget-dialog", title, body, footer, close)
            .size(::ui::chrome::EditorSize::Wide)
    }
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
        board_window()
    }
    fn board_window() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("editor")
            .content(|| {
                let draft = signal(Config::parse(lattide_config::DEFAULT).unwrap());
                view()
                    .child(text(move || draft.with(|c| format!("{:?}", c.bar_zones()))))
                    .child(editor(
                        draft,
                        signal(Clock),
                        signal(BarTab::Layout),
                        crate::SettingsHistory(signal(::ui::nav::History::with_details(Page::Bar))),
                        || {},
                    ))
            })
            .into_element()
    }
    #[test]
    fn widget_control_ids_are_unique_and_independent_of_content_and_placement() {
        let mut config = Config::parse(lattide_config::DEFAULT).unwrap();
        let mut ids = std::collections::HashSet::new();
        for widget in Widget::ALL {
            let buttons = controls(&config, widget);
            assert!(ids.insert(buttons.board) && ids.insert(buttons.library));
        }
        for _ in 0..lattide_config::MAX_WIDGETS {
            let id = config.add_custom().unwrap();
            let buttons = controls(&config, Custom(id));
            assert!(
                ids.insert(buttons.board)
                    && ids.insert(buttons.library)
                    && ids.insert(buttons.edit.unwrap())
            );
            config.custom_mut(id).unwrap().name = "测试组件".into();
            config.place_widget(Custom(id), Some(Zone::Middle), 0);
            assert!(buttons == controls(&config, Custom(id)));
        }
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
    fn keyboard_focus_returns_to_chip_after_dismissing_settings() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(440.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:bar-launcher").unwrap();
        app.press_keys(&["tab", "tab", "enter"]).unwrap();
        app.wait_for("id:widget-done").unwrap();
        let rect = app
            .screen()
            .layout("id:widget-done")
            .unwrap()
            .unwrap()
            .bounds;
        assert!(
            rect.origin.y.0 > 0. && rect.origin.y.0 + rect.size.height.0 <= 440.,
            "{rect:?}"
        );
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:widget-dialog", std::time::Duration::from_secs(1))
            .unwrap();
        app.press_key("shift+f10").unwrap();
        app.wait_for("id:widget-menu-settings").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:widget-menu-settings", std::time::Duration::from_secs(1))
            .unwrap();
        app.press_key("space").unwrap();
        app.wait_for("id:widget-done").unwrap();
        app.press("id:widget-middle").unwrap();
        app.press("id:widget-done").unwrap();
        app.wait_for_gone("id:widget-dialog", std::time::Duration::from_secs(1))
            .unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("id:widget-done", std::time::Duration::from_secs(1))
            .unwrap();
    }
    #[test]
    fn context_menu_and_keyboard_open_the_same_settings() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(840.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:bar-clock").unwrap();
        assert!(!app.shows("id:widget-dialog"));
        app.right_click("id:bar-clock").unwrap();
        app.wait_for("id:widget-menu-panels").unwrap();
        app.press("id:widget-menu-middle").unwrap();
        app.wait_for("[[Launcher, Workspaces], [Title, Clock], [Media, Center]]")
            .unwrap();
        app.press_key("shift+f10").unwrap();
        app.wait_for_within("id:widget-menu-earlier", std::time::Duration::from_secs(1))
            .unwrap();
        app.wait_for("id:widget-menu-panels").unwrap();
        app.press("id:widget-menu-earlier").unwrap();
        app.wait_for("[[Launcher, Workspaces], [Clock, Title], [Media, Center]]")
            .unwrap();
        app.press("id:widget-menu").unwrap();
        app.press("id:widget-menu-settings").unwrap();
        app.wait_for("id:widget-dialog").unwrap();
        app.press("id:widget-background").unwrap();
        app.press("id:color-picker-swatch-7").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:color-picker", std::time::Duration::from_secs(1))
            .unwrap();
        app.wait_for("id:widget-dialog").unwrap();
        app.press("id:widget-background").unwrap();
        app.press("id:color-picker-swatch-7").unwrap();
        app.press("id:color-picker-confirm").unwrap();
        app.wait_for("#414855").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:widget-dialog", std::time::Duration::from_secs(1))
            .unwrap();
        app.press("id:bar-clock").unwrap();
        app.wait_for("#414855").unwrap();
        app.press("id:widget-done").unwrap();
    }
    #[component]
    fn LargeTextBoard() -> impl IntoElement {
        global::<::ui::TextScale>().set(::ui::TextScale(1.25));
        board_window()
    }
    #[test]
    fn narrow_board_moves_across_rows_and_back_to_empty_center() -> Result<(), String> {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<LargeTextBoard>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(390.), px(760.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let title = "id:bar-title";
        app.wait_for(title)?;
        app.settle();
        let bounds =
            |app: &nsh_testing::Headless, id| app.screen().layout(id).unwrap().unwrap().bounds;
        let origin = bounds(&app, title).origin;
        let media = bounds(&app, "id:bar-media").origin;
        assert!(media.y > origin.y);
        app.drag(
            title,
            Point::new(media.x - origin.x, media.y - origin.y),
            Default::default(),
        )?;
        app.wait_for("[[Launcher, Workspaces], [], [Media, Title, Center, Clock]]")?;
        let moved = bounds(&app, title).origin;
        app.drag(
            title,
            Point::new(origin.x - moved.x, origin.y - moved.y),
            Default::default(),
        )?;
        app.wait_for("[[Launcher, Workspaces], [Title], [Media, Center, Clock]]")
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
        assert!(!app.shows("id:widget-dialog"));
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
