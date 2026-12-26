//! One selected instance across the arrangement board and the custom inspector.
//! All controls edit the settings draft. Preview never executes user code.
mod panel;
mod project;
mod sharing;
mod sources;
mod templates;

use super::*;
use ::ui::button::{ButtonVariant, button as command};
use lattide_config::{CustomWidget, NodeKind, Widget, WidgetAction, WidgetId, WidgetNode};
use nsh_base::SelectItem;

#[derive(Clone, Copy)]
struct Editor {
    draft: Signal<Config>,
    selected: Signal<Widget>,
    message: Signal<String>,
}

impl Editor {
    fn select(self, id: WidgetId) {
        self.selected.set(Widget::Custom(id));
        self.message.set(String::new());
    }
    fn insert(self, create: impl FnOnce(&mut Config) -> Result<WidgetId, String>) {
        self.draft.update(|c| match create(c) {
            Ok(id) => {
                self.select(id);
                if c.custom(id).is_some_and(|w| w.tsx.is_some()) {
                    self.message
                        .set("已添加独立副本。预览会运行代码，请先确认来源可信。".into());
                } else if c.custom(id).is_some_and(|w| !w.script.is_empty()) {
                    self.message
                        .set("脚本已停用。请先在“脚本”中检查代码，确认信任后再启用。".into());
                }
            }
            Err(e) => self.message.set(e),
        })
    }
}

#[derive(Clone, Copy)]
struct Instance {
    editor: Editor,
    id: WidgetId,
}
impl Instance {
    // Bindings on outgoing controls may run once after deletion or reload.
    fn read<T: Default>(self, f: impl FnOnce(&CustomWidget) -> T) -> T {
        self.editor
            .draft
            .with(|c| c.custom(self.id).map(f).unwrap_or_default())
    }
    fn edit(self, f: impl FnOnce(&mut CustomWidget)) {
        self.editor.draft.update(|c| {
            if let Some(w) = c.custom_mut(self.id) {
                f(w);
            }
        })
    }
}

fn tool(id: &'static str, label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    labelled_button(label, id, label, || false, press)
}

fn note(value: impl IntoReactive<SharedString>) -> impl IntoElement {
    text(value)
        .text_color(move || palette().muted)
        .text_size(scaled_text(13.5))
}

pub(super) fn editor(
    draft: Signal<Config>,
    selected: Signal<Widget>,
    active: Signal<BarTab>,
) -> impl IntoElement {
    let editor = Editor {
        draft,
        selected,
        message: signal(String::new()),
    };
    let current = computed(move || {
        draft.with(|c| {
            if let Widget::Custom(id) = selected.get()
                && c.custom(id).is_some()
            {
                return Some(id);
            }
            c.custom_widgets.first().map(|w| w.id)
        })
    });
    // Loading a different program from disk invalidates an open preview,
    // even when the same instance is still selected.
    let inspected = computed(move || {
        current
            .get()
            .map(|id| (id, draft.with(|c| c.custom(id).and_then(|w| w.tsx.clone()))))
    });
    let create = |label, id, template| {
        tool(id, label, move || {
            editor.insert(|c| templates::create(c, template))
        })
    };
    let tools = view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(create("新建", "custom-add", templates::Template::Basic))
        .child(create(
            "系统监控",
            "custom-monitor",
            templates::Template::Monitor,
        ))
        .child(create(
            "计数器",
            "custom-counter",
            templates::Template::Counter,
        ))
        .child(tool("custom-tsx", "新建 TSX", move || {
            editor.insert(|c| c.import_custom(crate::studio::EXAMPLE))
        }))
        .child(tool("custom-import", "导入", move || {
            sharing::import(editor)
        }));
    view()
        .gap_4()
        .child(
            section("自定义组件")
                .description(move || -> SharedString {
                    if !draft.with(|c| c.bar) {
                        return "状态栏已关闭，可先编辑，再到布局页开启。".into();
                    }
                    if current.get().is_none() {
                        "新建组件、从模板开始或导入 TOML。新组件放在右区。".into()
                    } else {
                        "新建或导入会添加独立实例，脚本默认关闭。".into()
                    }
                })
                .child(view().px_5().pb_3().child(tools))
                .child(when(
                    move || current.get().is_some(),
                    move || {
                        setting_row(
                            palette,
                            "当前组件",
                            choice(
                                "custom-select",
                                "当前组件",
                                move || {
                                    draft.with(|c| {
                                        c.custom_widgets
                                            .iter()
                                            .map(|w| {
                                                SelectItem::new(
                                                    w.id.as_str().to_owned(),
                                                    format!("{} · {}", w.name, w.id.as_str()),
                                                )
                                            })
                                            .collect()
                                    })
                                },
                                move || {
                                    current
                                        .get()
                                        .map(|id| id.as_str().to_owned())
                                        .unwrap_or_default()
                                },
                                move |key| {
                                    if let Ok(id) = WidgetId::parse(key) {
                                        editor.select(id);
                                    }
                                },
                            ),
                        )
                        .divided(true)
                    },
                ))
                .child(when(
                    move || !editor.message.with(String::is_empty),
                    move || {
                        text(move || editor.message.get())
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().text)
                            .px_5()
                            .pb_3()
                            .test_id("custom-message")
                    },
                )),
        )
        .child(dynamic(move || match inspected.get() {
            Some((id, _)) => {
                untracked(|| inspector(Instance { editor, id }, active).into_element())
            }
            None => sources::permissions(editor).into_element(),
        }))
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Bar,
    Panel,
    Actions,
    Data,
    Script,
}

fn inspector(item: Instance, active: Signal<BarTab>) -> impl IntoElement {
    let Instance { editor, id } = item;
    let tsx = item.read(|w| w.tsx.is_some());
    let tab = signal(Tab::Bar);
    let option = move |id, label, target| {
        option_button(
            palette,
            id,
            label,
            move || tab.get() == target,
            move || tab.set(target),
        )
    };
    let remove = signal(false);
    let operations = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(tool("custom-duplicate", "创建副本", move || {
            editor.insert(|c| c.duplicate_custom(id))
        }))
        .child(tool("custom-export", "导出 TOML", move || {
            sharing::export(item)
        }))
        .child(view().flex_1())
        .child(when(
            move || !remove.get(),
            move || {
                command(palette, "删除")
                    .spoken("删除当前组件")
                    .variant(ButtonVariant::Danger)
                    .test_id("custom-remove")
                    .on_press(move || remove.set(true))
            },
        ))
        .child(when(
            move || remove.get(),
            move || {
                view()
                    .flex_row()
                    .gap_2()
                    .child(tool("custom-cancel", "取消", move || remove.set(false)))
                    .child(
                        command(palette, "确认删除")
                            .variant(ButtonVariant::Danger)
                            .test_id("custom-confirm")
                            .on_press(move || {
                                editor.draft.update(|c| {
                                    c.remove_custom(id);
                                });
                                editor.message.set(
                                    "组件已从草稿移除。保存前可重新加载以放弃所有修改。".into(),
                                );
                            }),
                    )
            },
        ));
    let content = if tsx {
        project::inspector(item, active).into_element()
    } else {
        view()
            .gap_4()
            .child(
                view().items_start().child(
                    option_group(palette)
                        .child(option("custom-basic", "顶栏", Tab::Bar))
                        .child(option("custom-panel", "面板", Tab::Panel))
                        .child(option("custom-actions", "动作", Tab::Actions))
                        .child(option("custom-data", "数据", Tab::Data))
                        .child(option("custom-script-tab", "脚本", Tab::Script)),
                ),
            )
            .child(dynamic(move || {
                let tab = tab.get();
                untracked(|| match tab {
                    Tab::Bar => basic(item, active).into_element(),
                    Tab::Panel => panel::editor(item).into_element(),
                    Tab::Data => sources::editor(item).into_element(),
                    Tab::Actions => actions(item).into_element(),
                    Tab::Script => script(item).into_element(),
                })
            }))
            .into_element()
    };
    view().gap_4().child(content).child(operations).child(note(
        "导出包含脚本源码和来源名称，分享前请检查敏感内容。授权不会随文件导出。",
    ))
}

fn bindings(id: &'static str, append: impl Fn(&str) + 'static) -> impl IntoElement {
    setting_row(
        palette,
        "插入字段",
        choice(
            id,
            "在末尾插入字段",
            || {
                [
                    ("name", "组件名称"),
                    ("workspace", "工作区"),
                    ("windows", "窗口数量"),
                    ("title", "窗口标题"),
                    ("time", "带秒时间"),
                    ("clock", "时钟"),
                    ("date", "日期"),
                    ("cpu", "处理器"),
                    ("memory", "内存"),
                    ("volume", "音量"),
                    ("media", "媒体"),
                    ("build", "构建状态"),
                    ("state", "开关状态"),
                    ("value", "来源值"),
                    ("detail", "详情"),
                    ("status", "来源状态"),
                    ("percent", "百分比"),
                    ("script", "脚本文字"),
                ]
                .into_iter()
                .map(|(key, title)| SelectItem::new(key, format!("{title}  {{{key}}}")))
                .collect()
            },
            String::new,
            move |key| append(&format!("{{{key}}}")),
        ),
    )
    .help("添加到文字末尾")
    .divided(true)
}

fn basic(item: Instance, active: Signal<BarTab>) -> impl IntoElement {
    let Instance { editor, id } = item;
    let draft = editor.draft;
    let widget = Widget::Custom(id);
    view().gap_4().child(
        section("顶栏内容")
            .description("预览使用示例数据。间距、颜色和位置在布局页调整。")
            .trailing(tool("custom-place", "编排与样式", move || {
                editor.select(id);
                active.set(BarTab::Layout);
            }))
            .child(
                view().px_5().pb_3().child(
                    view()
                        .px_3()
                        .h(px(42.))
                        .flex_row()
                        .items_center()
                        .rounded_lg()
                        .overflow_hidden()
                        .bg(move || {
                            let base = draft
                                .with(|c| lattide_desktop_shell::bar_palette(c.appearance()))
                                .base;
                            AdaptiveColor::rgb(base, base)
                        })
                        .child(super::bar_editor::sample(draft, move || widget, || None)),
                ),
            )
            .child(
                setting_row(
                    palette,
                    "名称",
                    field(
                        "custom-name",
                        "组件名称",
                        move || item.read(|w| w.name.clone()),
                        move |s| item.edit(|w| w.name = s.into()),
                    ),
                )
                .divided(true),
            )
            .child(
                setting_row(
                    palette,
                    "标签",
                    field(
                        "custom-label",
                        "顶栏标签",
                        move || item.read(|w| w.label.clone()),
                        move |s| item.edit(|w| w.label = s.into()),
                    ),
                )
                .divided(true),
            )
            .child(bindings("custom-bind", move |s| {
                item.edit(|w| w.label.push_str(s))
            }))
            .child(::ui::setting::numeric_row_named(
                palette,
                "custom-width",
                "宽度",
                (24., 480., 1.),
                " px",
                move || item.read(|w| w.width) as f64,
                move |v| item.edit(|w| w.width = v as u16),
            )),
    )
}

fn action(
    id: &'static str,
    label: &'static str,
    read: impl Fn() -> WidgetAction + Copy + 'static,
    edit: impl Fn(WidgetAction) + 'static,
) -> impl IntoElement {
    use WidgetAction::*;
    setting_row(
        palette,
        label,
        choice(
            id,
            label,
            || {
                [
                    (None, "无动作"),
                    (Popup, "打开弹窗"),
                    (Sidebar, "打开侧栏"),
                    (Toggle, "切换状态"),
                    (Launcher, "启动器"),
                    (Center, "控制中心"),
                    (Overview, "窗口概览"),
                    (Settings, "设置"),
                    (Shortcuts, "快捷键"),
                    (ToggleEffects, "切换窗口效果"),
                    (Width, "切换列宽"),
                    (PreviousWorkspace, "上一工作区"),
                    (NextWorkspace, "下一工作区"),
                ]
                .into_iter()
                .map(|(a, name)| SelectItem::new(a.key(), name))
                .chain((1..=9).map(|n| SelectItem::new(Workspace(n).key(), format!("工作区 {n}"))))
                .collect()
            },
            move || read().key(),
            move |s| {
                if let Ok(a) = WidgetAction::parse(s) {
                    edit(a)
                }
            },
        ),
    )
    .divided(true)
}

fn actions(item: Instance) -> impl IntoElement {
    let bind = move |id,
                     label,
                     field: fn(&CustomWidget) -> WidgetAction,
                     set: fn(&mut CustomWidget, WidgetAction)| {
        action(
            id,
            label,
            move || item.read(field),
            move |v| item.edit(|w| set(w, v)),
        )
    };
    section("顶栏操作")
        .description("弹窗与侧栏共用面板内容。切换状态可配合 {state} 显示开关。")
        .child(bind(
            "custom-click",
            "左键",
            |w| w.on_click,
            |w, v| w.on_click = v,
        ))
        .child(bind(
            "custom-right",
            "右键",
            |w| w.on_right,
            |w, v| w.on_right = v,
        ))
        .child(bind(
            "custom-middle",
            "中键",
            |w| w.on_middle,
            |w, v| w.on_middle = v,
        ))
        .child(bind(
            "custom-scroll-up",
            "滚轮向上",
            |w| w.on_scroll_up,
            |w, v| w.on_scroll_up = v,
        ))
        .child(bind(
            "custom-scroll-down",
            "滚轮向下",
            |w| w.on_scroll_down,
            |w, v| w.on_scroll_down = v,
        ))
}

fn script(item: Instance) -> impl IntoElement {
    let error = signal(String::new());
    let enabled = switch(
        palette,
        || "启用此脚本".into(),
        move || item.read(|w| w.script_enabled),
        || false,
        move |enabled| {
            let msg = if enabled && item.read(|w| w.script.trim().is_empty()) {
                "请先填写脚本"
            } else if enabled
                && item
                    .editor
                    .draft
                    .with(|c| c.custom_widgets.iter().filter(|w| w.script_enabled).count() >= 8)
            {
                "最多同时启用 8 个脚本"
            } else {
                item.edit(|w| w.script_enabled = enabled);
                item.editor.message.set(String::new());
                ""
            };
            error.set(msg.into());
        },
    )
    .test_id("custom-script-enabled");
    let code = javascript_editor(
        move || item.read(|w| w.script.clone()),
        move |s| {
            error.set(String::new());
            item.edit(|w| {
                if w.script != s {
                    w.script = s.into();
                    w.script_enabled = false;
                }
            })
        },
    );
    let section = section("JavaScript")
        .description(
            "只启用你信任的脚本。保存后在独立进程中运行，预览不会执行。修改代码后需要重新启用。",
        )
        .child(when(
            move || !item.editor.draft.with(|c| c.external_enabled),
            move || {
                view().px_5().pb_3().child(note(
                    "脚本已全局暂停。要运行脚本，请在“数据”中打开“允许外部数据与脚本”。",
                ))
            },
        ))
        .child(
            setting_row(palette, "启用此脚本", enabled)
                .help(move || format!("{} / 16384 字节", item.read(|w| w.script.len())))
                .divided(true),
        )
        .child(when(
            move || !error.with(String::is_empty),
            move || {
                text(move || error.get())
                    .text_color(move || palette().error)
                    .text_size(scaled_text(13.5))
                    .px_5()
                    .pb_3()
            },
        ))
        .child(view().px_5().pb_4().child(code));
    view().gap_3().child(section)
        .child(note("函数参数为 event、data 和实例状态 state。事件有 init、tick、click、right、middle、scroll_up、scroll_down 和 button。data.button 从 1 开始计数。"))
        .child(note("返回对象可含 text、detail、percent、foreground、background、visible 和 action。标签使用 {script} 显示 text。"))
        .child(note("事件动作设为“无动作”时，脚本才可用 action 请求动作。"))
        .child(note("示例  return { text: data.clock, visible: true };"))
}

#[cfg(test)]
mod tests;
