use crate::ui::*;
use ::ui::{chrome, scale, scaled_text};
use lattide_config::{Config, Effects, Rule, Style};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Scope {
    Global,
    Group(usize),
    App(usize),
}
use self::Scope::*;
impl Scope {
    pub fn values(self, c: &Config) -> (bool, Effects) {
        match self {
            Global => c.scope(None),
            Group(i) => c.group_scope(i),
            App(i) => c.scope(Some(i)),
        }
    }
    pub fn style_ref(self, c: &Config) -> Option<&Style> {
        match self {
            Global => None,
            Group(i) => c.groups.get(i).map(|g| &g.style),
            App(i) => c.rules.get(i).map(|r| &r.style),
        }
    }
    pub fn style(self, c: &mut Config) -> Option<&mut Style> {
        match self {
            Global => None,
            Group(i) => c.groups.get_mut(i).map(|g| &mut g.style),
            App(i) => c.rules.get_mut(i).map(|r| &mut r.style),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum List {
    Apps,
    Groups,
    Auto,
}

pub fn page(draft: Signal<Config>) -> impl IntoElement {
    settings_page(
        "规则",
        signal(List::Apps),
        [
            (List::Apps, "rules-apps", "应用规则"),
            (List::Groups, "rules-groups", "应用分组"),
            (List::Auto, "rules-auto", "自动编组"),
        ],
        move |list| controls(draft, list).into_element(),
    )
}

fn layout_only(s: &Style) -> Style {
    Style {
        floating: s.floating,
        workspace: s.workspace,
        column_width: s.column_width,
        placement: s.placement,
        focus_on_open: s.focus_on_open,
        ..Default::default()
    }
}

fn summary(c: &Config, scope: Scope) -> (String, String, String) {
    let Some(s) = scope.style_ref(c) else {
        return Default::default();
    };
    let (name, detail, parent) = match scope {
        App(i) => {
            let r = &c.rules[i];
            let mut details = vec![];
            if let Some(title) = &r.title {
                details.push(format!("标题含「{title}」"));
            }
            if let Some(class) = &r.class {
                details.push(format!("类名 {class}"));
            }
            (r.exe.clone(), details.join(" · "), c.group(&r.exe))
        }
        Group(i) => {
            let g = &c.groups[i];
            (
                g.name.clone(),
                if g.apps.is_empty() {
                    "尚未添加程序".into()
                } else {
                    g.apps.join("、")
                },
                None,
            )
        }
        Global => return Default::default(),
    };
    let mut states = vec![];
    if scope.values(c).0 {
        states.push("保持浮动".to_string());
    } else {
        if let Some(n) = s.workspace {
            states.push(format!("工作区 {n}"));
        }
        if let Some(n) = s.column_width {
            states.push(format!("列宽 {n}%"));
        }
        if let Some(pos) = s.placement {
            use lattide_config::Placement::*;
            states.push(
                match pos {
                    Left => "左侧",
                    Right => "右侧",
                    First => "首列",
                    Last => "末列",
                    Stack => "堆叠",
                    Tab => "标签页",
                }
                .into(),
            );
        }
        if let Some(focus) = s.focus_on_open {
            states.push(
                if focus {
                    "打开时聚焦"
                } else {
                    "后台打开"
                }
                .into(),
            );
        }
        if states.is_empty() {
            states.push(
                if s.floating == Some(false) {
                    "平铺"
                } else {
                    "继承布局"
                }
                .into(),
            );
        }
    }
    states.push(if *s != layout_only(s) {
        "自定义效果".into()
    } else if let Some(g) = parent {
        format!("继承「{}」", g.name)
    } else {
        "跟随全局效果".into()
    });
    (name, detail, states.join(" · "))
}

fn controls(draft: Signal<Config>, list: List) -> impl IntoElement {
    let groups = list == List::Groups;
    let auto = list == List::Auto;
    let editing = signal_with(None::<(usize, ElementRef)>, SignalEquals::Never);
    let add_ref = element_ref();
    let count = move || {
        draft.with(|c| {
            if auto {
                c.window_groups.len()
            } else if groups {
                c.groups.len()
            } else {
                c.rules.len()
            }
        })
    };
    let (title, add, id, prefix) = if auto {
        ("自动编组", "新增编组", "auto-add", "auto")
    } else if groups {
        ("应用分组", "新增分组", "group-add", "group")
    } else {
        ("应用规则", "新增规则", "rule-add", "rule")
    };
    let actions = view()
        .flex_row()
        .gap_2()
        .child(when(
            move || groups && count() == 0,
            move || {
                named_button(
                    "载入推荐预设",
                    "group-presets",
                    || false,
                    move || {
                        draft.update(|c| {
                            c.groups = Config::parse(lattide_config::DEFAULT).unwrap().groups
                        });
                    },
                )
            },
        ))
        .child(
            ::ui::button::button(palette, add)
                .test_id(id)
                .focus_ref(add_ref)
                .on_press(move || editing.set(Some((count(), add_ref)))),
        );
    // Rules and groups have no size limit or persistent ID. Use fixed ordinal
    // slots, independent of the user's executable names and matching text.
    let rows = each(
        move || (0..count()).collect::<Vec<_>>(),
        |i| *i,
        move |slot, _| {
            let i = slot.get();
            let edit_ref = element_ref();
            let row = computed(move || {
                draft.with(|c| {
                    if auto {
                        c.window_groups
                            .get(i)
                            .map(|g| {
                                (
                                    g.name.clone(),
                                    if g.tabbed {
                                        "标签页".into()
                                    } else {
                                        "堆叠".into()
                                    },
                                    g.apps.join(" → "),
                                )
                            })
                            .unwrap_or_default()
                    } else {
                        summary(c, if groups { Group(i) } else { App(i) })
                    }
                })
            });
            let action = move |key: &'static str, label: &'static str, danger: bool| {
                ::ui::button::surface_button(palette)
                    .test_id(format!("{prefix}-{key}-{i}"))
                    .spoken(move || {
                        row.with(|(name, detail, _)| format!("{label}{name} {detail}").into())
                    })
                    .height(36.)
                    .padding(13., 0.)
                    .fill(move || {
                        if danger {
                            palette().panel
                        } else {
                            palette().inset
                        }
                    })
                    .border_width(|| 0.)
                    .child(text(label).text_size(scaled_text(14.)).text_color(move || {
                        if danger {
                            palette().danger
                        } else {
                            palette().text
                        }
                    }))
            };
            view()
                .test_id(&format!("{prefix}-row-{i}"))
                .border_t_1()
                .border_color(move || palette().hairline)
                .flex_row()
                .items_center()
                .px_5()
                .py_4()
                .gap_2()
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            text(move || row.get().0)
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(scaled_text(15.))
                                .text_color(move || palette().text),
                        )
                        .child(when(
                            move || row.with(|r| !r.1.is_empty()),
                            move || {
                                text(move || row.get().1)
                                    .truncate()
                                    .text_size(scaled_text(13.5))
                                    .text_color(move || palette().muted)
                            },
                        ))
                        .child(
                            text(move || row.get().2)
                                .text_size(scaled_text(13.5))
                                .text_color(move || palette().muted),
                        ),
                )
                .child(
                    action("edit", "编辑", false)
                        .focus_ref(edit_ref)
                        .on_press(move || editing.set(Some((i, edit_ref)))),
                )
                .child(action("remove", "删除", true).on_press(move || {
                    draft.update(|c| {
                        if auto {
                            c.window_groups.remove(i);
                        } else if groups {
                            c.groups.remove(i);
                        } else {
                            c.rules.remove(i);
                        }
                    })
                }))
        },
    );
    view()
        .child(
            section(title)
                .trailing(actions)
                .child(when(
                    move || count() == 0,
                    move || {
                        section_note(
                            "rules-empty",
                            if auto {
                                "将同一工作区内的多个程序合并为标签页或上下堆叠。"
                            } else if groups {
                                "暂无分组。可载入预设或新建分组。"
                            } else {
                                "暂无规则。新增规则可指定程序的布局与窗口效果。"
                            },
                        )
                    },
                ))
                .child(rows),
        )
        .child(dynamic(move || {
            let (i, trigger) = editing.get()?;
            Some(untracked(|| {
                let close = move || {
                    editing.set(None);
                    trigger.focus();
                };
                if auto {
                    return crate::windows::auto_dialog(draft, i, close).into_element();
                }
                let mut local = draft.get_untracked();
                let new = i == count();
                if new {
                    if groups {
                        local.groups.push(Default::default());
                    } else {
                        local.rules.push(Rule::default());
                    }
                }
                let scope = if groups { Group(i) } else { App(i) };
                let title = if new {
                    add
                } else if groups {
                    "编辑分组"
                } else {
                    "编辑规则"
                };
                edit_dialog(draft, signal(local), scope, title, close).into_element()
            }))
        }))
}

fn edit_dialog(
    main: Signal<Config>,
    draft: Signal<Config>,
    target: Scope,
    title: &'static str,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let effects = signal(false);
    let error = signal(String::new());
    track_dialog();
    let tabs = chrome::segmented_bar(|| "规则设置".into(), palette, scale::radius)
        .child(
            chrome::segmented_tab(
                || "匹配与布局".into(),
                move || !effects.get(),
                move || effects.set(false),
                palette,
                scale::radius,
            )
            .test_id("rule-match"),
        )
        .child(
            chrome::segmented_tab(
                || "窗口效果".into(),
                move || effects.get(),
                move || effects.set(true),
                palette,
                scale::radius,
            )
            .test_id("rule-effects"),
        );
    let body = dynamic(move || {
        let show = effects.get();
        untracked(|| {
            if show {
                crate::window_page::overrides(draft, target).into_element()
            } else {
                matching(draft, target).into_element()
            }
        })
    });
    let apply = move || {
        let mut local = draft.get_untracked();
        if let Group(i) = target {
            local.groups[i].apps = local.groups[i]
                .apps
                .iter()
                .map(|a| a.trim())
                .filter(|a| !a.is_empty())
                .map(String::from)
                .collect();
        }
        if let Err(e) = local.validate_rules() {
            error.set(e);
            return;
        }
        main.update(|c| match target {
            App(_) => c.rules = local.rules,
            Group(_) => c.groups = local.groups,
            Global => unreachable!(),
        });
        close();
    };
    let footer = view()
        .gap_2()
        .child(when(
            move || !error.with(String::is_empty),
            move || {
                text(move || error.get())
                    .test_id("rule-error")
                    .text_size(scaled_text(13.5))
                    .text_color(move || palette().error)
            },
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(
                    move || effects.get(),
                    move || {
                        labelled_button(
                            "重置覆盖",
                            "rule-reset",
                            "重置窗口效果和新窗口布局覆盖",
                            || false,
                            move || {
                                draft.update(|c| {
                                    if let Some(s) = target.style(c) {
                                        *s = Style {
                                            floating: s.floating,
                                            ..Default::default()
                                        };
                                    }
                                })
                            },
                        )
                    },
                ))
                .child(view().flex_1())
                .child(named_button("取消", "rule-cancel", || false, close))
                .child(named_button("确认", "rule-confirm", || true, apply)),
        );
    chrome::editor_dialog(palette, "rule-dialog", title, body, footer, close)
        .size(chrome::EditorSize::Wide)
        .header(tabs)
        .reset_scroll_on(move || effects.get())
}

fn matching(draft: Signal<Config>, scope: Scope) -> impl IntoElement {
    // The dialog owns this snapshot. Its target cannot move while editing.
    let card = match scope {
        App(i) => {
            let exe = form_field(
                "exe",
                "程序文件名",
                None,
                move || draft.with(|c| c.rules[i].exe.clone()),
                move |s| draft.update(|c| c.rules[i].exe = s.into()),
            );
            let filter = move |id, label, title: bool| {
                form_field(
                    id,
                    label,
                    Some(if title {
                        "留空匹配所有标题"
                    } else {
                        "精确匹配，留空不限"
                    }),
                    move || {
                        draft.with(|c| {
                            let rule = &c.rules[i];
                            if title { &rule.title } else { &rule.class }
                                .clone()
                                .unwrap_or_default()
                        })
                    },
                    move |s| {
                        draft.update(|c| {
                            let rule = &mut c.rules[i];
                            let value = if title {
                                &mut rule.title
                            } else {
                                &mut rule.class
                            };
                            *value = (!s.is_empty()).then(|| s.into());
                        })
                    },
                )
            };
            section("规则匹配")
                .description(move || {
                    draft.with(|c| {
                        c.group(&c.rules[i].exe).map_or_else(
                            || "继承全局效果".into(),
                            |g| format!("继承分组 · {}", g.name),
                        )
                    })
                })
                .child(exe)
                .child(filter("rule-title", "标题包含", true))
                .child(filter("rule-class", "窗口类名", false))
        }
        Group(i) => {
            let name = form_field(
                "group-name",
                "分组名称",
                None,
                move || draft.with(|c| c.groups[i].name.clone()),
                move |s| draft.update(|c| c.groups[i].name = s.into()),
            );
            let apps = form_field(
                "apps",
                "程序列表",
                Some("用逗号分隔多个 .exe 文件名"),
                move || draft.with(|c| c.groups[i].apps.join(",")),
                move |s| {
                    draft.update(|c| {
                        c.groups[i].apps = s.split([',', '，']).map(String::from).collect()
                    })
                },
            );
            section("分组匹配").child(name).child(apps)
        }
        Global => unreachable!(),
    };
    let floating = move || draft.with(|c| scope.values(c).0);
    let toggle = switch(
        palette,
        || "保持浮动".into(),
        floating,
        || false,
        move |v| {
            draft.update(|c| {
                if let Some(s) = scope.style(c) {
                    s.floating = Some(v);
                }
            })
        },
    )
    .test_id("rule-floating");
    view()
        .gap_4()
        .child(
            card.child(
                setting_row(palette, "保持浮动", toggle)
                    .help("浮动窗口保留应用原有外观和位置")
                    .divided(true),
            ),
        )
        .child(when(
            move || !floating(),
            move || crate::window_page::layout::opening(draft, scope),
        ))
}
