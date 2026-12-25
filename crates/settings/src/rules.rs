use crate::ui::*;
use ::ui::scaled_text;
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
    fn index(self) -> usize {
        match self {
            Global => 0,
            Group(i) | App(i) => i,
        }
    }
}
pub fn controls(draft: Signal<Config>, scope: Signal<Scope>) -> impl IntoElement {
    let groups = move || matches!(scope.get(), Scope::Group(_));
    let count = move || {
        draft.with(|c| {
            if groups() {
                c.groups.len()
            } else {
                c.rules.len()
            }
        })
    };
    let select = move |i| scope.set(if groups() { Scope::Group(i) } else { App(i) });
    let nav = move |delta: isize| {
        let n = count();
        if n > 0 {
            select((scope.get().index() as isize + delta).rem_euclid(n as isize) as usize);
        }
    };
    let add = move || {
        draft.update(|c| {
            if groups() {
                c.groups.push(lattide_config::Group::default())
            } else {
                c.rules.push(Rule::default())
            }
        });
        select(count() - 1);
    };
    let toolbar = view().flex_row().items_center().child(
        option_group(palette)
            .child(option_button(
                palette,
                "全局",
                "全局",
                move || scope.get() == Global,
                move || scope.set(Global),
            ))
            .child(option_button(
                palette,
                "应用分组",
                "应用分组",
                groups,
                move || scope.set(Scope::Group(0)),
            ))
            .child(option_button(
                palette,
                "应用规则",
                "应用规则",
                move || matches!(scope.get(), App(_)),
                move || scope.set(App(0)),
            )),
    );
    let current = move || scope.get().index();
    let actions = when(
        move || scope.get() != Global,
        move || {
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(when(groups, move || button("新增分组", || false, add)))
                .child(when(
                    move || !groups(),
                    move || button("新增规则", || false, add),
                ))
                .child(when(
                    move || groups() && count() == 0,
                    move || {
                        button(
                            "载入四组预设",
                            || false,
                            move || {
                                draft.update(|c| {
                                    c.groups =
                                        Config::parse(lattide_config::DEFAULT).unwrap().groups
                                })
                            },
                        )
                    },
                ))
                .child(when(
                    move || count() > 0,
                    move || {
                        view()
                            .flex_row()
                            .gap_2()
                            .items_center()
                            .child(button("上一条", || false, move || nav(-1)))
                            .child(
                                text(move || format!("{} / {}", current() + 1, count()))
                                    .tabular_nums()
                                    .px_1()
                                    .text_size(scaled_text(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || palette().muted),
                            )
                            .child(button("下一条", || false, move || nav(1)))
                            .child(button(
                                "继承效果",
                                || false,
                                move || {
                                    draft.update(|c| {
                                        if let Some(s) = scope.get().style(c) {
                                            *s = Style {
                                                floating: s.floating,
                                                ..Default::default()
                                            }
                                        }
                                    })
                                },
                            ))
                            .child(danger_button("删除", move || {
                                let i = current();
                                select(0);
                                draft.update(|c| {
                                    if groups() {
                                        c.groups.remove(i);
                                    } else {
                                        c.rules.remove(i);
                                    }
                                });
                            }))
                    },
                ))
        },
    );
    let panel = when(
        move || scope.get() != Global && count() > 0,
        move || {
            let app = when(
                move || !groups(),
                move || {
                    let exe = field(
                        "exe",
                        "程序文件名",
                        move || {
                            draft.with(|c| {
                                c.rules
                                    .get(current())
                                    .map(|r| r.exe.clone())
                                    .unwrap_or_default()
                            })
                        },
                        move |s| {
                            draft.update(|c| {
                                if let Some(r) = c.rules.get_mut(current()) {
                                    r.exe = s.into()
                                }
                            })
                        },
                    );
                    let filter = move |id, label, title: bool| {
                        let input = field(
                            id,
                            label,
                            move || {
                                draft.with(|c| {
                                    c.rules
                                        .get(current())
                                        .and_then(|r| {
                                            if title {
                                                r.title.clone()
                                            } else {
                                                r.class.clone()
                                            }
                                        })
                                        .unwrap_or_default()
                                })
                            },
                            move |s| {
                                draft.update(|c| {
                                    if let Some(r) = c.rules.get_mut(current()) {
                                        let field = if title { &mut r.title } else { &mut r.class };
                                        *field = (!s.is_empty()).then(|| s.into())
                                    }
                                })
                            },
                        );
                        setting_row(palette, label, input).divided(true)
                    };
                    view()
                        .child(setting_row(palette, "程序文件名", exe).divided(true))
                        .child(filter("rule-title", "标题包含", true).help("留空匹配所有标题"))
                        .child(filter("rule-class", "窗口类名", false).help("精确匹配，留空不限"))
                        .child(
                            text(move || {
                                draft.with(|c| {
                                    c.rules
                                        .get(current())
                                        .and_then(|r| c.group(&r.exe))
                                        .map_or("继承全局效果".into(), |g| {
                                            format!("继承分组 · {}", g.name)
                                        })
                                })
                            })
                            .px_5()
                            .pb_3()
                            .text_color(move || palette().muted)
                            .text_size(scaled_text(13.5)),
                        )
                },
            );
            let group = when(groups, move || {
                let name = field(
                    "group-name",
                    "分组名称",
                    move || {
                        draft.with(|c| {
                            c.groups
                                .get(current())
                                .map(|g| g.name.clone())
                                .unwrap_or_default()
                        })
                    },
                    move |s| {
                        draft.update(|c| {
                            if let Some(g) = c.groups.get_mut(current()) {
                                g.name = s.into()
                            }
                        })
                    },
                );
                let apps = field(
                    "apps",
                    "程序列表",
                    move || {
                        draft.with(|c| {
                            c.groups
                                .get(current())
                                .map(|g| g.apps.join(","))
                                .unwrap_or_default()
                        })
                    },
                    move |s| {
                        draft.update(|c| {
                            if let Some(g) = c.groups.get_mut(current()) {
                                g.apps = s.split([',', '，']).map(String::from).collect()
                            }
                        })
                    },
                );
                view()
                    .child(setting_row(palette, "分组名称", name).divided(true))
                    .child(
                        setting_row(palette, "程序列表", apps)
                            .help("用逗号分隔多个 .exe 文件名")
                            .divided(true),
                    )
            });
            let floating = switch(
                palette,
                || "保持浮动".into(),
                move || draft.with(|c| scope.get().values(c).0),
                || false,
                move |b| {
                    draft.update(|c| {
                        if let Some(s) = scope.get().style(c) {
                            s.floating = Some(b)
                        }
                    })
                },
            );
            section_card(palette, move || {
                if groups() {
                    "分组匹配"
                } else {
                    "规则匹配"
                }
            })
            .child(app)
            .child(group)
            .child(
                setting_row(palette, "保持浮动", floating)
                    .help("浮动窗口保留应用原有外观和位置")
                    .divided(true),
            )
        },
    );
    view().gap_3p5().child(toolbar).child(actions).child(panel)
}
