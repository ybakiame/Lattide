//! Nine permanent workspace identities. Edit a private row before updating the shared document.
use crate::ui::*;
use ::ui::{
    button::{ButtonVariant, button},
    chrome,
    form::{Choice, FieldNote, SelectItem},
    input::input,
    list,
    scale::{self, ControlSize, Type, space},
    table::{self, Column},
};
use lattide_config::{Config, WorkspaceLayout};
use nsh_core::prelude::*;

const MODES: [(&str, &str, Option<WorkspaceLayout>); 4] = [
    ("inherit", "跟随全局", None),
    ("scroll", "连续", Some(WorkspaceLayout::Scroll)),
    ("paged", "翻页", Some(WorkspaceLayout::Paged)),
    ("adaptive", "智能填充", Some(WorkspaceLayout::Adaptive)),
];

#[derive(Clone, PartialEq)]
struct Row {
    name: String,
    mode: Option<WorkspaceLayout>,
}

impl Row {
    fn read(c: &Config, i: usize) -> Self {
        Self {
            name: c.workspace_names[i].clone(),
            mode: c.workspace_layouts.get(i).copied().flatten(),
        }
    }
    fn write(self, c: &mut Config, i: usize) {
        c.workspace_names[i] = self.name;
        c.set_workspace_layout(i, self.mode);
    }
}

fn label(mode: WorkspaceLayout) -> &'static str {
    match mode {
        WorkspaceLayout::Scroll => "连续",
        WorkspaceLayout::Paged => "翻页",
        WorkspaceLayout::Adaptive => "智能填充",
    }
}

#[derive(Clone, Copy)]
pub(super) struct Workspaces {
    draft: Signal<Config>,
    saved: Signal<Config>,
    undo: Signal<Vec<(usize, Row)>>,
    custom: Signal<bool>,
}

impl Workspaces {
    pub(super) fn new(draft: Signal<Config>) -> Self {
        let saved =
            use_context::<crate::Baseline>().map_or_else(|| signal(draft.get_untracked()), |b| b.0);
        let undo = signal(Vec::new());
        effect(move || {
            saved.with(|_| ());
            undo.set(Vec::new());
        });
        Self {
            draft,
            saved,
            undo,
            custom: signal(false),
        }
    }

    fn edit(self, i: usize, close: impl Fn() + Copy + 'static) -> impl IntoElement {
        track_dialog();
        let initial = self.draft.with_untracked(|c| Row::read(c, i));
        let name = signal(initial.name.clone());
        let mode = signal(initial.mode);
        let note = computed(move || {
            name.with(|s| match lattide_config::validate_workspace_name(s) {
                Ok(()) => FieldNote::Help("留空显示编号".into()),
                Err(e) => FieldNote::Error(e.into()),
            })
        });
        let blocked = computed(move || {
            note.get().invalid()
                || (mode.get() == initial.mode && name.with(|n| n == &initial.name))
        });
        let apply = move || {
            if blocked.get() {
                return;
            }
            self.draft.update(|c| {
                self.undo.update(|v| v.push((i, Row::read(c, i))));
                Row {
                    name: name.get(),
                    mode: mode.get(),
                }
                .write(c, i)
            });
            close();
        };
        let global = if self.draft.with_untracked(|c| c.page_columns) {
            WorkspaceLayout::Paged
        } else {
            WorkspaceLayout::Scroll
        };
        let fields = view()
            .gap(scale::field_gap)
            .text_color(move || palette().text)
            .child(
                view()
                    .gap(px(space::XS))
                    .child(
                        view()
                            .flex_row()
                            .justify_between()
                            .child(Type::Label.apply("名称"))
                            .child(
                                Type::Caption
                                    .apply(move || {
                                        format!("{} / 24", name.with(|s| s.chars().count()))
                                    })
                                    .text_color(move || {
                                        if note.get().invalid() {
                                            palette().error
                                        } else {
                                            palette().muted
                                        }
                                    }),
                            ),
                    )
                    .child(
                        input(palette, "工作区名称")
                            .test_id("workspace-name")
                            .auto_focus(true)
                            .select_on_focus(true)
                            .auto_correct(false)
                            .value(move || name.get())
                            .on_change(move |v| name.set(v.into()))
                            .invalid(move || note.get().invalid())
                            .description(move || note.get().text())
                            .on_submit(move |_| apply()),
                    )
                    .child(
                        Type::Supporting
                            .apply(move || note.get().text())
                            .accessibility_live_region(|| nsh_core::LiveRegion::Polite)
                            .text_color(move || {
                                if note.get().invalid() {
                                    palette().error
                                } else {
                                    palette().muted
                                }
                            }),
                    ),
            )
            .child(
                view()
                    .gap(px(space::XS))
                    .child(Type::Label.apply("窗口布局"))
                    .child(
                        Choice::new("workspace-layout", "窗口布局")
                            .full_width()
                            .stable_keys()
                            .render(
                                palette,
                                move || {
                                    MODES
                                        .map(|(key, title, m)| {
                                            SelectItem::new(
                                                key,
                                                if m.is_none() {
                                                    format!("跟随全局（{}）", label(global))
                                                } else {
                                                    title.to_owned()
                                                },
                                            )
                                        })
                                        .to_vec()
                                },
                                move || MODES.iter().find(|m| m.2 == mode.get()).unwrap().0.into(),
                                move |key| {
                                    if let Some(m) = MODES.iter().find(|m| m.0 == key) {
                                        mode.set(m.2)
                                    }
                                },
                            ),
                    )
                    .child(
                        Type::Supporting
                            .apply(move || match mode.get().unwrap_or(global) {
                                WorkspaceLayout::Scroll => "按列连续滚动",
                                WorkspaceLayout::Paged => "按列宽分页显示",
                                WorkspaceLayout::Adaptive => "单列铺满，三列时右侧上下排列",
                            })
                            .text_color(move || palette().muted),
                    ),
            );
        let actions = view()
            .flex_row()
            .gap(scale::gap)
            .child(
                button(palette, "取消")
                    .test_id("workspace-cancel")
                    .on_press(close),
            )
            .child(
                button(palette, "写入草稿")
                    .test_id("workspace-confirm")
                    .variant(ButtonVariant::Primary)
                    .disabled(move || blocked.get())
                    .on_press(apply),
            );
        chrome::editor_dialog(
            palette,
            "workspace-dialog",
            format!("编辑工作区 {}", i + 1),
            fields,
            actions,
            close,
        )
    }

    pub(super) fn page(self) -> impl IntoElement {
        let Self {
            draft,
            saved,
            undo,
            custom,
        } = self;
        let edit = signal(None);
        let refs = [(); 9].map(|_| element_ref());
        let filters = [element_ref(), element_ref()];
        let body = element_ref();
        let filter = move |v| {
            custom.set(v);
            body.scroll_to(Point::new(px(0.), px(0.)), false);
        };
        let customized = move |i: usize| {
            draft.with(|c| {
                !c.workspace_names[i].is_empty()
                    || c.workspace_layouts.get(i).is_some_and(Option::is_some)
            })
        };
        let visible = move |i| !custom.get() || customized(i);
        let count = computed(move || (0..9).filter(|&i| customized(i)).count());
        let tabs = chrome::segmented_bar(|| "工作区筛选".into(), palette, scale::radius)
            .child(
                chrome::counted_tab(
                    || "全部".into(),
                    || 9,
                    move || !custom.get(),
                    move || filter(false),
                    palette,
                    scale::radius,
                )
                .test_id("workspace-all")
                .element_ref(&filters[0]),
            )
            .child(
                chrome::counted_tab(
                    || "已自定义".into(),
                    move || count.get(),
                    move || custom.get(),
                    move || filter(true),
                    palette,
                    scale::radius,
                )
                .test_id("workspace-custom")
                .element_ref(&filters[1]),
            );
        let rows = each(
            move || (0..9).filter(|&i| visible(i)).collect::<Vec<_>>(),
            |i| *i,
            move |index, _| {
                let i = index.get();
                let changed =
                    move || draft.with(|c| saved.with(|s| Row::read(c, i) != Row::read(s, i)));
                let layout = move || {
                    draft.with(|c| {
                        let mode = label(c.workspace_layout(i));
                        if c.workspace_layouts.get(i).is_some_and(Option::is_some) {
                            mode.into()
                        } else {
                            format!("全局 · {mode}")
                        }
                    })
                };
                let summary = move || Type::Data.apply(layout).text_color(move || palette().muted);
                table::row(palette)
                    .test_id(&format!("workspace-row-{i}"))
                    .child(Column::Index.cell(Type::Data.apply((i + 1).to_string())))
                    .child(
                        Column::Fill.cell(
                            view()
                                .min_w_0()
                                .child(
                                    Type::Emphasis
                                        .apply(move || {
                                            draft.with(|c| {
                                                let name = &c.workspace_names[i];
                                                if name.is_empty() {
                                                    "未命名".to_owned()
                                                } else {
                                                    name.clone()
                                                }
                                            })
                                        })
                                        .text_color(move || {
                                            if draft.with(|c| c.workspace_names[i].is_empty()) {
                                                palette().muted
                                            } else {
                                                palette().text
                                            }
                                        }),
                                )
                                .child(when(scale::narrow, summary))
                                .child(when(changed, || {
                                    Type::Caption
                                        .apply("未保存")
                                        .text_color(move || palette().primary)
                                })),
                        ),
                    )
                    .child(when(
                        || !scale::narrow(),
                        move || Column::Fill.cell(summary()),
                    ))
                    .child(
                        Column::Actions.cell(
                            button(palette, "编辑")
                                .size(ControlSize::Compact)
                                .variant(ButtonVariant::Ghost)
                                .test_id(format!("workspace-edit-{i}"))
                                .spoken(format!("编辑工作区 {}", i + 1))
                                .focus_ref(refs[i])
                                .on_press(move || edit.set(Some(i))),
                        ),
                    )
            },
        );
        let empty = move || custom.get() && count.get() == 0;
        chrome::page_column()
            .flex_1()
            .min_h_0()
            .gap(scale::gap)
            .child(
                setting_row(
                    palette,
                    "动态显示工作区",
                    switch(
                        palette,
                        || "动态显示工作区".into(),
                        move || draft.with(|c| c.dynamic_workspaces),
                        || false,
                        move |v| draft.update(|c| c.dynamic_workspaces = v),
                    )
                    .test_id("dynamic-workspaces"),
                )
                .flush()
                .help("保留当前、已命名和使用中的工作区，末尾预留一个空位"),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(scale::gap)
                    .child(tabs)
                    .child(when(
                        move || !undo.with(Vec::is_empty),
                        move || {
                            button(palette, "撤销")
                                .size(ControlSize::Compact)
                                .test_id("workspace-undo")
                                .spoken("撤销上次工作区修改")
                                .on_press(move || {
                                    undo.update(|stack| {
                                        if let Some((i, row)) = stack.pop() {
                                            draft.update(|c| row.write(c, i));
                                        }
                                    });
                                    if undo.with(Vec::is_empty) {
                                        filters[custom.get() as usize].focus()
                                    }
                                })
                        },
                    )),
            )
            .child(when(empty, move || {
                list::empty(
                    palette,
                    "还没有自定义名称或布局的工作区。",
                    button(palette, "显示全部")
                        .test_id("workspace-show-all")
                        .on_press(move || {
                            filter(false);
                            filters[0].focus()
                        }),
                )
            }))
            .child(
                table::table("工作区布局")
                    .flex_1()
                    .min_h_0()
                    .style_when(empty, |s| s.hidden())
                    .child(
                        table::header(palette)
                            .child(Column::Index.head(palette, "编号"))
                            .child(
                                Column::Fill.heading(
                                    Type::Label
                                        .apply(|| {
                                            if scale::narrow() {
                                                "名称与布局"
                                            } else {
                                                "名称"
                                            }
                                        })
                                        .text_color(move || palette().muted),
                                ),
                            )
                            .child(when(
                                || !scale::narrow(),
                                || Column::Fill.head(palette, "窗口布局"),
                            ))
                            .child(Column::Actions.head(palette, "操作")),
                    )
                    .child(scroll().flex_1().min_h_0().element_ref(&body).child(rows)),
            )
            .child(dynamic(move || {
                let i = edit.get()?;
                Some(untracked(|| {
                    self.edit(i, move || {
                        edit.set(None);
                        if visible(i) {
                            refs[i].focus()
                        } else {
                            filters[1].focus()
                        }
                    })
                }))
            }))
    }
}
