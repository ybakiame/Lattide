//! A working, in-memory example of Lattide's nine workspace settings.
//! Shared by the desktop screenshot host and the headless integration test.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    button::{ButtonVariant, button, button_fn},
    chrome,
    form::{Choice, SelectItem},
    input::input,
    scale::{self, ControlSize, Density, Type, VisualStyle, space},
    setting::{option_button_named, option_group},
    status::{self, BadgeTone},
    table::{self, Column},
};

const MODES: [(&str, &str); 4] = [
    ("global", "跟随全局"),
    ("scroll", "连续"),
    ("paged", "翻页"),
    ("adaptive", "智能填充"),
];

#[derive(Clone, Debug, Default, PartialEq)]
struct Workspace {
    name: String,
    layout: usize,
}

type Rows = [Workspace; 9];

#[derive(Clone, Copy, Default, PartialEq)]
enum Feedback {
    #[default]
    Idle,
    Reset,
    Undone,
    Saving,
    Failed,
    Saved,
}

#[derive(Clone, PartialEq)]
struct Draft {
    saved: Rows,
    rows: Rows,
    // The whole nine-slot snapshot makes a batch reset one undo step.
    undo: Vec<Rows>,
    feedback: Feedback,
}

impl Draft {
    fn write(&mut self, index: usize, next: Workspace) {
        self.undo.push(self.rows.clone());
        self.rows[index] = next;
        self.feedback = Feedback::Idle;
        if self.rows == self.saved {
            self.undo.clear();
        }
    }

    fn reset(&mut self) {
        self.undo.push(std::mem::take(&mut self.rows));
        self.feedback = Feedback::Reset;
    }

    fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.rows = previous;
            self.feedback = Feedback::Undone;
        }
    }

    fn finish_save(&mut self, failed: bool) {
        if failed {
            self.feedback = Feedback::Failed;
        } else {
            self.saved.clone_from(&self.rows);
            self.undo.clear();
            self.feedback = Feedback::Saved;
        }
    }

    fn message(&self) -> String {
        let n = self
            .rows
            .iter()
            .zip(&self.saved)
            .filter(|(a, b)| a != b)
            .count();
        match self.feedback {
            Feedback::Saving => "正在保存工作区设置…".into(),
            Feedback::Failed => "保存超时，草稿已保留".into(),
            Feedback::Saved => "工作区设置已保存".into(),
            Feedback::Reset if n == 0 => "已恢复为上次保存的设置".into(),
            Feedback::Reset => "已恢复默认值，尚未保存".into(),
            Feedback::Undone if n == 0 => "已撤销，没有未保存的更改".into(),
            Feedback::Undone => format!("已撤销，仍有 {n} 个工作区未保存"),
            Feedback::Idle if n == 0 => "更改在保存设置后生效".into(),
            Feedback::Idle => format!("{n} 个工作区有未保存的更改"),
        }
    }

    fn custom(&self, i: usize) -> bool {
        self.rows[i].layout != 0 || !self.rows[i].name.is_empty()
    }
}

fn error(name: &str) -> &'static str {
    if name.trim() != name {
        "请去掉名称首尾的空格"
    } else if name.chars().count() > 24 {
        "名称不能超过 24 个字符"
    } else if name.chars().any(char::is_control) {
        "请移除控制字符"
    } else {
        ""
    }
}

fn edit(
    p: impl Palette,
    draft: Signal<Draft>,
    index: usize,
    initial_name: Option<&'static str>,
    saving: bool,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let current = draft.with_untracked(|d| d.rows[index].clone());
    let name = signal(initial_name.unwrap_or(&current.name).to_owned());
    let layout = signal(current.layout);
    let message = computed(move || name.with(|s| error(s)));
    let invalid = move || !message.get().is_empty();
    let help = move || {
        if invalid() {
            message.get()
        } else {
            "留空时显示工作区编号"
        }
    };
    let blocked =
        move || invalid() || (layout.get() == current.layout && name.with(|s| *s == current.name));
    let reject_submit = blocked.clone();
    let commit = move || {
        if reject_submit() {
            return;
        }
        draft.update(|d| {
            d.write(
                index,
                Workspace {
                    name: name.get(),
                    layout: layout.get(),
                },
            )
        });
        close();
    };
    let submit = commit.clone();
    let fields = view()
        .gap(scale::field_gap)
        .child(
            view()
                .gap(px(space::XS))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(Type::Label.apply("名称"))
                        .child(
                            Type::Caption
                                .apply(move || format!("{} / 24", name.with(|s| s.chars().count())))
                                .test_id("name-count")
                                .text_color(move || {
                                    if name.with(|s| s.chars().count()) > 24 {
                                        p().error
                                    } else {
                                        p().muted
                                    }
                                }),
                        ),
                )
                .child(
                    input(p, "名称")
                        .test_id("name")
                        .auto_focus(!saving)
                        .disabled(move || saving)
                        .select_on_focus(initial_name.is_none())
                        .auto_correct(false)
                        .value(move || name.get())
                        .on_change(move |s| name.set(s.into()))
                        .invalid(invalid)
                        .description(move || help().into())
                        .on_submit(move |_| submit()),
                )
                .child(
                    Type::Supporting
                        .apply(help)
                        .accessibility_live_region(|| nsh_core::LiveRegion::Polite)
                        .text_color(move || if invalid() { p().error } else { p().muted }),
                ),
        )
        .child(
            view()
                .gap(px(space::XS))
                .child(Type::Label.apply("窗口布局"))
                .child(
                    Choice::new("layout", "窗口布局")
                        .disabled(move || saving)
                        .stable_keys()
                        .full_width()
                        .render(
                            p,
                            || {
                                MODES
                                    .map(|(key, title)| SelectItem::new(key, title))
                                    .to_vec()
                            },
                            move || MODES[layout.get()].0.into(),
                            move |key| {
                                if let Some(i) = MODES.iter().position(|(value, _)| *value == key) {
                                    layout.set(i);
                                }
                            },
                        ),
                )
                .child(
                    Type::Supporting
                        .apply(move || match layout.get() {
                            1 => "按列连续滚动",
                            2 => "按列宽分页显示",
                            3 => "单列铺满，三列时在右侧上下排列",
                            _ => "随全局布局设置一起更改",
                        })
                        .text_color(move || p().muted)
                        .accessibility_live_region(|| nsh_core::LiveRegion::Polite),
                ),
        );
    let actions = view()
        .flex_row()
        .gap(px(space::SM))
        .child(button(p, "取消").test_id("cancel").on_press(close))
        .child(
            button(p, "写入草稿")
                .variant(ButtonVariant::Primary)
                .test_id("commit")
                .disabled(blocked)
                .loading(move || saving, "写入中…")
                .on_press(commit),
        );
    chrome::editor_dialog(
        p,
        "editor",
        format!("编辑工作区 {}", index + 1),
        fields.text_color(move || p().text),
        actions,
        close,
    )
}

#[derive(Clone, Copy, Default)]
pub enum Scene {
    #[default]
    List,
    Editor {
        name: Option<&'static str>,
    },
    Saving,
    Retry,
    Long,
    Changed,
    Empty,
}

fn initial_draft(scene: Scene) -> Draft {
    let mut initial: [Workspace; 9] = Default::default();
    for (item, (name, layout)) in
        initial
            .iter_mut()
            .zip([("开发", 1), ("资料查阅", 2), ("沟通", 3)])
    {
        *item = Workspace {
            name: name.into(),
            layout,
        };
    }
    if matches!(scene, Scene::Long) {
        initial[0].name = "设计系统与跨平台应用交互测试记录归档".into();
    }
    if matches!(scene, Scene::Empty) {
        initial = Default::default();
    }
    let mut data = Draft {
        saved: initial.clone(),
        rows: initial,
        undo: Vec::new(),
        feedback: Feedback::Idle,
    };
    if matches!(scene, Scene::Changed | Scene::Retry) {
        data.write(
            1,
            Workspace {
                name: "设计资料".into(),
                layout: 3,
            },
        );
    }
    data
}

pub fn page(p: impl Palette, scene: Scene) -> impl IntoElement {
    with_status(p, scene, |_| {})
}

pub fn with_status(
    p: impl Palette,
    scene: Scene,
    report: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let draft = signal(initial_draft(scene));
    let confirming = signal(false);
    let fail_once = signal(matches!(scene, Scene::Retry));
    let feedback = computed(move || draft.with(|d| d.feedback));
    let busy = move || feedback.get() == Feedback::Saving;
    let dirty = move || draft.with(|d| d.rows != d.saved);
    effect(move || report(dirty()));
    let retry = move || feedback.get() == Feedback::Failed;
    let can_undo = move || draft.with(|d| !d.undo.is_empty());
    let reset_ref = element_ref();
    let undo_ref = element_ref();
    let save_ref = element_ref();
    let show_all_ref = element_ref();
    let return_to_retry = signal(false);
    let custom = signal(matches!(scene, Scene::Empty));
    let editing = signal(match scene {
        Scene::Editor { name } => Some((0usize, name)),
        Scene::Saving => Some((0, Some("开发环境"))),
        _ => None,
    });
    let saving = signal(matches!(scene, Scene::Saving));
    let refs = [(); 9].map(|_| element_ref());
    let all_tab = element_ref();
    let custom_tab = element_ref();
    // During a save the filter and empty-state link remain navigable.
    // Do not steal focus if the user moved on before a failure arrived.
    for target in [all_tab, custom_tab, show_all_ref] {
        target.on_focus_in(move || return_to_retry.set(false));
    }
    let body = element_ref();
    let visible = move |i: usize| !custom.get() || draft.with(|d| d.custom(i));
    let count = computed(move || draft.with(|d| (0..9).filter(|&i| d.custom(i)).count()));
    let filter = move |only_custom| {
        return_to_retry.set(false);
        if custom.get() != only_custom {
            custom.set(only_custom);
            body.scroll_to(Point::new(px(0.), px(0.)), false);
        }
    };
    let tabs = chrome::segmented_bar(|| "显示范围".into(), p, scale::radius)
        .child(
            chrome::counted_tab(
                || "全部".into(),
                || 9,
                move || !custom.get(),
                move || filter(false),
                p,
                scale::radius,
            )
            .test_id("all")
            .element_ref(&all_tab),
        )
        .child(
            chrome::counted_tab(
                || "已自定义".into(),
                move || count.get(),
                move || custom.get(),
                move || filter(true),
                p,
                scale::radius,
            )
            .test_id("custom")
            .element_ref(&custom_tab),
        );

    let (number, name, layout, action) =
        (Column::Index, Column::Fill, Column::Fill, Column::Actions);
    let rows = each(
        move || (0..9).filter(|&i| visible(i)).collect::<Vec<_>>(),
        |&i| i,
        move |slot, _| {
            let i = slot.get();
            let inherited = move || draft.with(|d| d.rows[i].layout == 0);
            let unnamed = move || draft.with(|d| d.rows[i].name.is_empty());
            let changed = move || draft.with(|d| d.saved[i] != d.rows[i]);
            table::row(p)
                .test_id(&format!("row-{i}"))
                .child(
                    number.cell(
                        Type::Data
                            .apply((i + 1).to_string())
                            .text_color(move || p().muted),
                    ),
                )
                .child(
                    name.cell(
                        view()
                            .style_when(
                                || !scale::narrow(),
                                |s| s.flex_row().items_center().gap(px(space::SM)),
                            )
                            .child(
                                Type::Emphasis
                                    .apply(move || {
                                        draft.with(|d| {
                                            if d.rows[i].name.is_empty() {
                                                "—".into()
                                            } else {
                                                d.rows[i].name.clone()
                                            }
                                        })
                                    })
                                    .min_w_0()
                                    .flex_shrink(1.)
                                    .text_color(
                                        move || if unnamed() { p().muted } else { p().text },
                                    ),
                            )
                            .child(when(changed, move || {
                                Type::Caption
                                    .apply("未保存")
                                    .flex_shrink_0()
                                    .text_color(move || p().primary)
                            })),
                    ),
                )
                .child(
                    layout.cell(
                        Type::Data
                            .apply(move || draft.with(|d| MODES[d.rows[i].layout].1))
                            .text_color(move || if inherited() { p().muted } else { p().text }),
                    ),
                )
                .child(
                    action.cell(
                        button(p, "编辑")
                            .spoken(format!("编辑工作区 {}", i + 1))
                            .test_id(format!("edit-{i}"))
                            .size(ControlSize::Compact)
                            .variant(ButtonVariant::Ghost)
                            .disabled(busy)
                            .focus_ref(refs[i])
                            .on_press(move || editing.set(Some((i, None)))),
                    ),
                )
        },
    );
    let empty = move || custom.get() && count.get() == 0;
    let records = table::table("工作区布局")
        .test_id("workspaces")
        .flex_1()
        .min_h_0()
        .style_when(empty, |s| s.hidden())
        .child(
            table::header(p)
                .test_id("columns")
                .child(number.head(p, "编号"))
                .child(name.head(p, "名称"))
                .child(layout.head(p, "窗口布局"))
                .child(action.head(p, "操作")),
        )
        .child(
            scroll()
                .test_id("rows")
                .element_ref(&body)
                .flex_1()
                .child(rows),
        );
    let focus_filter = move || {
        if custom.get() {
            custom_tab.focus()
        } else {
            all_tab.focus()
        }
    };
    let undo = when(can_undo, move || {
        button(p, "撤销")
            .spoken("撤销上次工作区修改")
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Compact)
            .test_id("undo")
            .focus_ref(undo_ref)
            .disabled(busy)
            .on_press(move || {
                draft.update(Draft::undo);
                if !can_undo() {
                    focus_filter();
                }
            })
    });
    let save = move || {
        if busy() || !dirty() {
            return;
        }
        return_to_retry.set(true);
        draft.update(|d| d.feedback = Feedback::Saving);
        // Simulate a host acknowledgement only in this example. The timer
        // belongs to the mounted page and never touches the product.
        set_timeout(std::time::Duration::from_millis(900), move || {
            let failed = fail_once.get();
            draft.update(|d| d.finish_save(failed));
            fail_once.set(false);
            if failed && return_to_retry.get() {
                save_ref.focus();
            }
        });
    };
    let commands = view()
        .flex_row()
        .gap(px(space::SM))
        .child(
            button(p, "恢复默认…")
                .test_id("reset")
                .focus_ref(reset_ref)
                .variant(ButtonVariant::Ghost)
                .disabled(move || busy() || count.get() == 0)
                .on_press(move || confirming.set(true)),
        )
        .child(
            button_fn(p, move || {
                if retry() {
                    "重试保存".into()
                } else {
                    "保存设置".into()
                }
            })
            .test_id("save")
            .focus_ref(save_ref)
            .variant(ButtonVariant::Primary)
            .disabled(move || !dirty())
            .loading(busy, "保存中…")
            .on_press(save),
        );
    let status = status::action_bar(
        p,
        move || draft.with(Draft::message),
        move || match feedback.get() {
            Feedback::Failed => BadgeTone::Danger,
            Feedback::Saved => BadgeTone::Success,
            _ => BadgeTone::Neutral,
        },
        undo,
        commands,
    );
    let reset = when(
        move || confirming.get(),
        move || {
            chrome::danger_dialog(
                p,
                chrome::Confirmation {
                    id: "reset-dialog",
                    title: format!("重置 {} 个工作区？", count.get()).into(),
                    consequence: "清空自定义名称，布局改为跟随全局。\n保存前可以撤销。".into(),
                    cancel: "取消".into(),
                    confirm: "恢复默认".into(),
                },
                move || {
                    confirming.set(false);
                    reset_ref.focus();
                },
                move || {
                    draft.update(Draft::reset);
                    confirming.set(false);
                    // Undo may first mount in this update.
                    nsh_core::element::after_render(move || undo_ref.focus());
                },
            )
        },
    );
    chrome::page_frame(p)
        .child(
            chrome::page_column()
                .h_full()
                .py(scale::page_inset)
                .gap(scale::gap)
                .child(chrome::page_toolbar(p, "工作区", tabs))
                .child(when(empty, move || {
                    scroll().flex_1().min_h_0().child(
                        view()
                            .items_center()
                            .gap(scale::gap)
                            .py(scale::gap)
                            .child(
                                Type::Body
                                    .apply("还没有自定义工作区")
                                    .text_color(move || p().muted),
                            )
                            .child(
                                button(p, "查看全部")
                                    .test_id("show-all")
                                    .focus_ref(show_all_ref)
                                    .on_press(move || {
                                        filter(false);
                                        all_tab.focus();
                                    }),
                            ),
                    )
                }))
                .child(records)
                .child(status),
        )
        .child(reset)
        .child(dynamic(move || {
            editing.get().map(|(i, initial_name)| {
                edit(p, draft, i, initial_name, saving.get(), move || {
                    saving.set(false);
                    editing.set(None);
                    if visible(i) {
                        refs[i].focus();
                    } else {
                        custom_tab.focus();
                    }
                })
            })
        }))
}

/// Optional preview controls. Keep the mounted content, filter and draft intact.
pub fn compare(p: impl Palette, scene: Scene) -> impl IntoElement {
    let style = global::<VisualStyle>();
    let density = global::<Density>();
    let styles = option_group(p).children(
        [
            ("style-standard", "标准", VisualStyle::Standard),
            ("style-soft", "柔和", VisualStyle::Soft),
            ("style-minimal", "极简", VisualStyle::Minimal),
        ]
        .map(|(id, label, value)| {
            option_button_named(
                p,
                id,
                label,
                format!("视觉风格，{label}"),
                move || style.get() == value,
                move || style.set(value),
            )
        }),
    );
    let densities = option_group(p).children(
        [
            ("density-compact", "紧凑", Density::Compact),
            ("density-standard", "标准", Density::Standard),
            ("density-comfortable", "宽松", Density::Comfortable),
        ]
        .map(|(id, label, value)| {
            option_button_named(
                p,
                id,
                label,
                format!("界面密度，{label}"),
                move || density.get() == value,
                move || density.set(value),
            )
        }),
    );
    let group = |label: &'static str, options| {
        view()
            .flex_row()
            .items_center()
            .gap(px(space::SM))
            .child(Type::Label.apply(label))
            .child(options)
    };
    view()
        .size_full()
        .child(
            view()
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .justify_between()
                .style_when(scale::narrow, |s| s.flex_col().items_start())
                .px(scale::page_inset)
                .py(px(space::SM))
                .gap(px(space::SM))
                .bg(move || p().panel)
                .text_color(move || p().text)
                .border_b(px(scale::LINE))
                .border_color(move || p().hairline)
                .child(group("视觉风格", styles))
                .child(group("界面密度", densities)),
        )
        .child(view().flex_1().min_h_0().child(page(p, scene)))
}
