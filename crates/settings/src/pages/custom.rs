//! One selected instance across the arrangement board and the custom inspector.
//! All controls edit one draft. Running a TSX preview is opt-in.
mod catalog;
pub(super) use catalog::summary;
mod panel;
mod project;
mod sharing;
mod sources;
pub(super) use sources::permissions;
mod templates;

use super::*;
use ::ui::{
    button::{ButtonVariant, button as command},
    chrome,
    scale::{self, Type},
};
use lattide_config::{CustomWidget, NodeKind, Widget, WidgetAction, WidgetId, WidgetNode};
use nsh_base::SelectItem;

#[derive(Clone, Copy)]
pub(super) struct Editor {
    active: Signal<BarTab>,
    config_path: Stored<std::path::PathBuf>,
    history: crate::SettingsHistory,
    filter: Signal<catalog::Filter>,
    query: Signal<String>,
    draft: Signal<Config>,
    selected: Signal<Widget>,
    message: Signal<String>,
}

impl Editor {
    pub(super) fn new(
        draft: Signal<Config>,
        selected: Signal<Widget>,
        active: Signal<BarTab>,
        history: crate::SettingsHistory,
    ) -> Self {
        Self {
            draft,
            selected,
            active,
            history,
            config_path: use_context::<crate::SettingsPath>()
                .map(|p| p.0)
                .unwrap_or_else(|| stored(lattide_config::path())),
            filter: signal(catalog::Filter::All),
            query: signal(String::new()),
            message: signal(String::new()),
        }
    }
    fn select(self, id: WidgetId) {
        self.history.edit_widget(id);
        self.message.set(String::new());
    }
    fn leave(self, tab: BarTab) {
        self.active.set(tab);
        self.history.0.update(|h| h.visit(Page::Bar));
    }
    fn insert(self, create: impl FnOnce(&mut Config) -> Result<WidgetId, String>) {
        if let Err(e) = self.try_insert(create) {
            self.message.set(e);
        }
    }
    fn try_insert(
        self,
        create: impl FnOnce(&mut Config) -> Result<WidgetId, String>,
    ) -> Result<(), String> {
        // Navigation immediately mounts controls that read the draft.
        let mut next = self.draft.get_untracked();
        let id = create(&mut next)?;
        let scripted = next.custom(id).is_some_and(|w| !w.script.is_empty());
        self.draft.set(next);
        self.select(id);
        if scripted {
            self.message
                .set("脚本已停用，请在「脚本」中检查代码后再启用。".into());
        }
        Ok(())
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
    Type::Supporting
        .apply(value)
        .text_color(move || palette().muted)
}

impl Editor {
    fn feedback(self) -> impl IntoElement {
        when(
            move || !self.message.with(String::is_empty),
            move || {
                view()
                    .rounded_lg()
                    .px_3()
                    .py_2()
                    .bg(move || palette().inset)
                    .child(
                        text(move || self.message.get())
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().muted)
                            .test_id("custom-message"),
                    )
            },
        )
    }
    pub(super) fn details(self) -> impl IntoElement {
        let editor = self;
        let Self {
            draft, selected, ..
        } = self;
        // A program replaced by an external save needs a new opt-in preview.
        let inspected = computed(move || {
            draft.with(|c| match selected.get() {
                Widget::Custom(id) => c.custom(id).map(|w| (id, w.extension.clone())),
                _ => None,
            })
        });
        view()
            .flex_1()
            .w_full()
            .items_center()
            .min_h_0()
            .child(
                chrome::page_column()
                    .flex_shrink_0()
                    .pt_4()
                    .pb_3()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .style_when(scale::narrow, |s| s.flex_col().items_stretch())
                    .justify_between()
                    .child(chrome::page_title(palette, "编辑组件"))
                    .child(
                        ::ui::form::Choice::new("custom-select", "当前组件")
                            .placeholder("请选择")
                            .render(
                                palette,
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
                                move || match selected.get() {
                                    Widget::Custom(id) => id.as_str().to_owned(),
                                    _ => String::new(),
                                },
                                move |key| {
                                    if let Ok(id) = WidgetId::parse(key) {
                                        editor.select(id)
                                    }
                                },
                            ),
                    ),
            )
            .child(dynamic(move || match inspected.get() {
                Some((id, _)) => untracked(|| inspector(Instance { editor, id }).into_element()),
                None => view().into_element(),
            }))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Bar,
    Panel,
    Actions,
    Data,
    Script,
}

fn inspector(item: Instance) -> impl IntoElement {
    let editor = item.editor;
    // Keep the opt-in runtime alive across tabs, but scope it to this project.
    let preview = item
        .read(|w| w.extension.is_some())
        .then(|| project::preview(item));
    let tab = signal(Tab::Bar);
    let manage = signal(false);
    let option = move |id, label, target| {
        option_button(
            palette,
            id,
            label,
            move || tab.get() == target,
            move || {
                manage.set(false);
                editor.message.set(String::new());
                tab.set(target);
            },
        )
    };
    let mut tabs = option_group(palette).flex_wrap().max_w_full();
    tabs = if preview.is_some() {
        tabs.child(option("tsx-properties", "属性", Tab::Bar))
    } else {
        tabs.child(option("custom-basic", "顶栏", Tab::Bar))
            .child(option("custom-panel", "面板", Tab::Panel))
    };
    tabs = tabs
        .child(option("custom-actions", "动作", Tab::Actions))
        .child(option("custom-data", "数据", Tab::Data));
    if preview.is_none() {
        tabs = tabs.child(option("custom-script-tab", "脚本", Tab::Script));
    }
    view()
        .flex_1()
        .w_full()
        .items_center()
        .min_h_0()
        .child(
            chrome::page_column()
                .flex_shrink_0()
                .pb_3()
                .gap_3()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap_2()
                        .child(tabs)
                        .child(labelled_button(
                            "管理",
                            "custom-manage",
                            "管理当前组件",
                            move || manage.get(),
                            move || manage.update(|v| *v = !*v),
                        )),
                )
                .child(when(move || manage.get(), move || operations(item))),
        )
        .child(dynamic(move || {
            let target = tab.get();
            let body = untracked(|| match target {
                Tab::Bar => match preview {
                    Some(p) => project::properties(item, p).into_element(),
                    None => basic(item).into_element(),
                },
                Tab::Panel => panel::editor(item).into_element(),
                Tab::Data => sources::editor(item).into_element(),
                Tab::Actions => actions(item).into_element(),
                Tab::Script => script(item).into_element(),
            });
            settings_scroll(view().gap_3().child(editor.feedback()).child(body))
        }))
}

fn operations(item: Instance) -> impl IntoElement {
    let Instance { editor, id } = item;
    let remove = signal(false);
    let trigger = element_ref();
    let export_label = if item.read(|w| w.extension.is_some()) {
        "导出扩展包"
    } else {
        "导出 TOML"
    };
    let operations = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(tool("custom-duplicate", "创建副本", move || {
            editor.insert(|c| c.duplicate_custom(id))
        }))
        .child(tool("custom-export", export_label, move || {
            sharing::export(item)
        }))
        .child(view().flex_1())
        .child(command(palette,"删除").test_id("custom-remove").focus_ref(trigger)
            .spoken_fn(move ||format!("删除组件 {}",item.read(|w|w.name.clone())).into())
            .variant(ButtonVariant::Danger).on_press(move ||remove.set(true)))
        .child(when(move ||remove.get(),move || {
            track_dialog();
            chrome::danger_dialog(palette,chrome::Confirmation{
                id:"custom-delete-dialog",
                title:format!("删除组件「{}」？",item.read(|w|w.name.clone())).into(),
                consequence:if item.read(|w| w.extension.is_some()) {
                    "保存后卸载此实例并移除顶栏位置。最后一个引用移除后，完整的受管快照将被回收。开发目录保留。"
                } else {
                    "组件及其顶栏位置将从草稿移除。保存前可重新加载，保存后无法撤销。来源授权保留。"
                }.into(),
                cancel:"取消".into(),confirm:"删除组件".into(),
            },move ||{remove.set(false);trigger.focus()},move ||{
                editor.draft.update(|c|{ c.remove_custom(id); });
                editor.leave(BarTab::Library);
                editor.message.set("已从草稿移除，保存后生效。".into());
            })
        }));
    view()
        .gap_2()
        .p_3()
        .rounded_lg()
        .bg(move || palette().inset)
        .child(operations)
        .child(note("导出含源码和来源名，不含授权。分享前请检查敏感内容。"))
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
    .stack_when_narrow()
    .help("添加到文字末尾")
    .divided(true)
}

fn basic(item: Instance) -> impl IntoElement {
    let Instance { editor, id } = item;
    let draft = editor.draft;
    let widget = Widget::Custom(id);
    view().gap_4().child(
        section("顶栏内容")
            .description("使用示例数据预览，在编排中点击组件可调整位置和间距。")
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
            .child(form_field(
                "custom-name",
                "组件名称",
                None,
                move || item.read(|w| w.name.clone()),
                move |s| item.edit(|w| w.name = s.into()),
            ))
            .child(form_field(
                "custom-label",
                "顶栏标签",
                None,
                move || item.read(|w| w.label.clone()),
                move |s| item.edit(|w| w.label = s.into()),
            ))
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

const ACTIONS: [(WidgetAction, &str); 13] = {
    use WidgetAction::*;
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
};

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
                ACTIONS
                    .into_iter()
                    .map(|(a, name)| SelectItem::new(a.key(), name))
                    .chain(
                        (1..=9).map(|n| SelectItem::new(Workspace(n).key(), format!("工作区 {n}"))),
                    )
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
    .stack_when_narrow()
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
        .description(if item.read(|w| w.extension.is_some()) {
            "选择每个手势触发的桌面动作。"
        } else {
            "弹窗与侧栏共用面板。切换状态后可用 {state} 显示结果。"
        })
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
    let help = signal(false);
    let reference = when(
        move || help.get(),
        || {
            view().gap_2().px_5().pb_3()
            .child(note(
                "参数为 event、data 和实例状态 state。事件有 init、tick、click、right、middle、scroll_up、scroll_down 和 button。data.button 从 1 开始计数。",
            ))
            .child(note(
                "返回 text、detail、percent、foreground、background、visible 或 action。用 {script} 显示 text。",
            ))
            .child(note("事件设为「无动作」时，脚本才可用 action 请求动作。"))
            .child(note("示例  return { text: data.clock, visible: true };"))
        },
    );
    section("JavaScript")
        .trailing(named_button(
            "脚本参考",
            "custom-script-help",
            move || help.get(),
            move || help.update(|v| *v = !*v),
        ))
        .description("仅启用可信脚本。保存后在独立进程运行，修改后需重新启用。")
        .child(reference)
        .child(when(
            move || !item.editor.draft.with(|c| c.external_enabled),
            move || {
                view().px_5().pb_3().child(note(
                    "脚本已暂停。可在「状态栏 → 权限」中开启外部数据与脚本。",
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
        .child(view().px_5().pb_4().child(code))
}

#[cfg(test)]
mod tests;
