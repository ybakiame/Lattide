use super::*;
use NodeKind::*;
use lattide_config::{WIDGET_ICONS, WidgetStyle};

const KINDS: [(NodeKind, &str, &str); 9] = [
    (Text, "text", "文本"),
    (Heading, "heading", "标题"),
    (Button, "button", "按钮"),
    (Divider, "divider", "分隔线"),
    (Progress, "progress", "进度条"),
    (Icon, "icon", "图标"),
    (Row, "row", "横排"),
    (Column, "column", "竖排"),
    (List, "list", "列表"),
];

fn container(kind: NodeKind) -> bool {
    matches!(kind, Row | Column | List)
}

fn node<'a>(nodes: &'a [WidgetNode], path: &[usize]) -> Option<&'a WidgetNode> {
    let (i, next) = path.split_first()?;
    let n = nodes.get(*i)?;
    if next.is_empty() {
        Some(n)
    } else {
        node(&n.children, next)
    }
}

fn children<'a>(
    mut nodes: &'a mut Vec<WidgetNode>,
    path: &[usize],
) -> Option<&'a mut Vec<WidgetNode>> {
    for &i in path {
        nodes = &mut nodes.get_mut(i)?.children;
    }
    Some(nodes)
}

fn key(path: &[usize]) -> String {
    path.iter()
        .map(|i| (i + 1).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn outline(nodes: &[WidgetNode], prefix: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    for (i, n) in nodes.iter().enumerate() {
        prefix.push(i);
        out.push(prefix.clone());
        outline(&n.children, prefix, out);
        prefix.pop();
    }
}

fn caption(n: &WidgetNode) -> String {
    let kind = KINDS.iter().find(|k| k.0 == n.kind).unwrap().2;
    if container(n.kind) {
        return format!("{kind} · {} 个子项", n.children.len());
    }
    let mut parts = vec![kind.to_string()];
    if n.kind != Divider && !n.text.is_empty() {
        parts.push(n.text.clone());
    }
    if n.kind == Button {
        parts.push(match n.action {
            WidgetAction::Workspace(i) => format!("工作区 {i}"),
            a => ACTIONS.iter().find(|v| v.0 == a).unwrap().1.into(),
        });
    }
    parts.join(" · ")
}

#[derive(Clone, Copy)]
struct Tree {
    item: Instance,
    path: Stored<Vec<usize>>,
    error: Signal<String>,
}
impl Tree {
    fn read<T: Default>(self, f: impl FnOnce(&WidgetNode) -> T) -> T {
        self.item.read(|w| {
            self.path
                .with(|p| node(&w.panel, p).map(f).unwrap_or_default())
        })
    }
    fn edit(self, f: impl FnOnce(&mut WidgetNode)) {
        self.path.with(|path| {
            self.item.edit(|w| {
                if let Some((&i, parent)) = path.split_last()
                    && let Some(n) = children(&mut w.panel, parent).and_then(|l| l.get_mut(i))
                {
                    f(n);
                }
            })
        });
    }
    // Validate the entire hierarchy before changing the shared draft.
    fn change(self, edit: impl FnOnce(&mut Vec<WidgetNode>, &[usize])) {
        self.item.edit(|w| {
            let mut candidate = w.clone();
            self.path.with(|path| edit(&mut candidate.panel, path));
            if let Err(e) = candidate.validate() {
                self.error.set(e);
                return;
            }
            self.error.set(String::new());
            w.panel = candidate.panel;
        });
    }
    fn remove(self) {
        self.change(|root, p| {
            if let Some((&i, parent)) = p.split_last()
                && let Some(list) = children(root, parent)
                && i < list.len()
            {
                list.remove(i);
            }
        });
    }
    fn shift(self, delta: isize) {
        self.change(|root, path| {
            if let Some((&i, parent)) = path.split_last()
                && let Some(list) = children(root, parent)
                && let Some(j) = i.checked_add_signed(delta).filter(|&j| j < list.len())
                && i < list.len()
            {
                list.swap(i, j);
            }
        });
    }
    fn outdent(self) {
        self.change(|root, p| {
            if let Some((&i, base)) = p.split_last()
                && let Some((&parent, ancestors)) = base.split_last()
                && let Some(list) = children(root, ancestors)
                && let Some(n) = list.get_mut(parent)
                && i < n.children.len()
            {
                let child = n.children.remove(i);
                list.insert(parent + 1, child);
            }
        });
    }
    fn indent(self) {
        self.change(|root, p| {
            if let Some((&i, parent)) = p.split_last()
                && let Some(list) = children(root, parent)
                && i > 0
                && i < list.len()
                && container(list[i - 1].kind)
            {
                let child = list.remove(i);
                list[i - 1].children.push(child);
            }
        });
    }
}

#[derive(Clone)]
struct Edit {
    path: Vec<usize>,
    append: bool,
    trigger: ElementRef,
}

fn preview(item: Instance, trial: impl Fn(&mut CustomWidget) + 'static) -> impl IntoElement {
    dynamic(move || {
        let widget = item.editor.draft.with(|c| c.custom(item.id).cloned());
        match widget {
            Some(mut widget) => {
                trial(&mut widget);
                untracked(|| crate::popup::custom::preview(widget).into_element())
            }
            None => view().into_element(),
        }
    })
}

pub(super) fn editor(item: Instance) -> impl IntoElement {
    let editing = signal_with(None::<Edit>, SignalEquals::Never);
    let error = signal(String::new());
    let add = element_ref();
    let paths = move || {
        item.read(|w| {
            let mut paths = vec![];
            outline(&w.panel, &mut vec![], &mut paths);
            paths
        })
    };
    let rows = each(
        paths,
        |p| p.clone(),
        move |slot, _| {
            let tree = Tree {
                item,
                path: stored(slot.get()),
                error,
            };
            entry(tree, editing)
        },
    );
    view()
        .gap_4()
        .child(
            section("弹窗与侧栏")
                .description("示例数据 · 预览中的按钮不会触发操作")
                .child(view().px_5().pb_4().child(preview(item, |_| {}))),
        )
        .child(
            section("面板条目")
                .description("右键或点「操作」排序、调整层级或添加子项。")
                .trailing(
                    command(palette, "添加条目")
                        .test_id("node-add")
                        .focus_ref(add)
                        .on_press(move || {
                            editing.set(Some(Edit {
                                path: vec![],
                                append: true,
                                trigger: add,
                            }))
                        }),
                )
                .child(when(
                    move || !error.with(String::is_empty),
                    move || {
                        text(move || error.get())
                            .text_color(move || palette().error)
                            .px_5()
                            .pb_3()
                    },
                ))
                .child(when(
                    move || item.read(|w| w.panel.is_empty()),
                    || section_note("node-empty", "暂无条目。添加文字、按钮或容器来组织面板。"),
                ))
                .child(rows),
        )
        .child(dynamic(move || {
            let edit = editing.get()?;
            Some(untracked(|| {
                error.set(String::new());
                let trigger = edit.trigger;
                dialog(item, edit, move || {
                    editing.set(None);
                    trigger.focus();
                })
                .into_element()
            }))
        }))
}

fn entry(tree: Tree, editing: Signal<Option<Edit>>) -> impl IntoElement {
    use nsh_base::ContextMenuEvents;
    let path = tree.path.get();
    let number = key(&path);
    let depth = path.len() - 1;
    let open = signal(false);
    let edit_ref = element_ref();
    let edit = move |append| {
        editing.set(Some(Edit {
            path: tree.path.get(),
            append,
            trigger: edit_ref,
        }))
    };
    let bounds = move || {
        tree.item.read(|w| {
            tree.path.with(|path| {
                let Some((&i, parent)) = path.split_last() else {
                    return (false, false, false);
                };
                let list = node(&w.panel, parent).map_or(&w.panel, |n| &n.children);
                (
                    i > 0,
                    i + 1 < list.len(),
                    i > 0 && list.get(i - 1).is_some_and(|n| container(n.kind)),
                )
            })
        })
    };
    let label = move || tree.read(caption);
    let trigger = ::ui::button::surface_button(palette)
        .test_id(format!("node-edit-{number}"))
        .spoken(move || format!("编辑条目，{}", label()).into())
        .focus_ref(edit_ref)
        .height(38.)
        .padding(8., 0.)
        .border_width(|| 0.)
        .fill(move || palette().panel)
        .child(
            view().flex_1().min_w_0().child(
                text(label)
                    .truncate()
                    .text_size(scaled_text(14.5))
                    .text_color(move || palette().text),
            ),
        )
        .child(
            text("编辑")
                .text_color(move || palette().primary)
                .text_size(scaled_text(14.)),
        )
        .on_press(move || edit(false));
    let menu = nsh_base::context_menu()
        .open(move || Some(open.get()))
        .on_open_change(move |e: &ContextMenuEvents| {
            if let ContextMenuEvents::OpenChange(value, _) = e {
                open.set(*value);
            }
        })
        .margin(px(8.))
        .popup_style(move |s| {
            ::ui::chrome::popup_surface(s, palette, || px(12.).into())
                .p_1()
                .w(px(186.))
        })
        .trigger(trigger)
        .child(menu_action(
            "node-edit",
            "编辑条目…",
            || false,
            move || edit(false),
        ))
        .child(menu_action(
            "node-child",
            "添加子项…",
            move || !tree.read(|n| container(n.kind)),
            move || edit(true),
        ))
        .child(menu_action(
            "node-up",
            "上移",
            move || !bounds().0,
            move || tree.shift(-1),
        ))
        .child(menu_action(
            "node-down",
            "下移",
            move || !bounds().1,
            move || tree.shift(1),
        ))
        .child(menu_action(
            "node-indent",
            "移入上一项",
            move || !bounds().2,
            move || tree.indent(),
        ))
        .child(menu_action(
            "node-outdent",
            "移出一层",
            move || depth == 0,
            move || tree.outdent(),
        ))
        .child(
            nsh_base::menu_separator()
                .h(px(1.))
                .my_1()
                .bg(move || palette().hairline),
        )
        .child(menu_action(
            "node-remove",
            "删除条目",
            || false,
            move || tree.remove(),
        ));
    view()
        .test_id(&format!("node-row-{number}"))
        .border_t_1()
        .border_color(move || palette().hairline)
        .flex_row()
        .items_center()
        .gap_2()
        .px_4()
        .py_2()
        .child(
            view()
                .ml(px(depth as f32 * 16.))
                .child(note(number.clone())),
        )
        .child(view().flex_1().min_w_0().child(menu))
        .child(
            command(palette, "操作")
                .test_id(format!("node-menu-{number}"))
                .spoken(format!("条目 {number} 的操作"))
                .on_press(move || open.set(true)),
        )
}

fn dialog(item: Instance, edit: Edit, close: impl Fn() + Copy + 'static) -> impl IntoElement {
    let draft = signal(item.editor.draft.get_untracked());
    let local = Instance {
        editor: Editor {
            draft,
            ..item.editor
        },
        ..item
    };
    let mut path = edit.path;
    if edit.append {
        local.edit(|w| {
            if let Some(list) = children(&mut w.panel, &path) {
                path.push(list.len());
                list.push(WidgetNode {
                    text: "新条目".into(),
                    ..Default::default()
                });
            }
        });
    }
    let error = signal(String::new());
    let tree = Tree {
        item: local,
        path: stored(path),
        error,
    };
    let apply = move || {
        let result = draft.with(|c| {
            c.custom(item.id)
                .map(|w| w.validate().map(|_| w.panel.clone()))
        });
        match result {
            Some(Ok(panel)) => {
                item.edit(|w| w.panel = panel);
                close();
            }
            Some(Err(e)) => error.set(e),
            None => close(),
        }
    };
    let color = signal(None::<(bool, u32)>);
    let sample = preview(local, move |w| {
        let Some((foreground, rgb)) = color.get() else {
            return;
        };
        tree.path.with(|p| {
            if let Some((&i, parent)) = p.split_last()
                && let Some(n) = children(&mut w.panel, parent).and_then(|nodes| nodes.get_mut(i))
            {
                let slot = if foreground {
                    &mut n.style.foreground
                } else {
                    &mut n.style.background
                };
                *slot = Some(format!("#{rgb:06X}"));
            }
        });
    });
    let body = view()
        .gap_4()
        .child(fields(tree, color))
        .child(section("面板预览").child(view().px_5().pb_4().child(sample)));
    let footer = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view().flex_1().min_w_0().child(
                text(move || error.get())
                    .text_size(scaled_text(13.))
                    .text_color(move || palette().error),
            ),
        )
        .child(tool("node-cancel", "取消", close))
        .child(named_button("确认", "node-confirm", || true, apply));
    track_dialog();
    ::ui::chrome::editor_dialog(
        palette,
        "node-dialog",
        if edit.append {
            "添加条目"
        } else {
            "编辑条目"
        },
        body,
        footer,
        close,
    )
    .size(::ui::chrome::EditorSize::Wide)
}

fn fields(tree: Tree, color: Signal<Option<(bool, u32)>>) -> impl IntoElement {
    let kind = move || tree.read(|n| n.kind);
    let select_kind = choice(
        "node-type",
        "条目类型",
        move || {
            let filled = tree.read(|n| !n.children.is_empty());
            KINDS
                .into_iter()
                .map(|(kind, key, title)| {
                    SelectItem::new(key, title).disabled(filled && !container(kind))
                })
                .collect()
        },
        move || KINDS.iter().find(|k| k.0 == kind()).unwrap().1.to_owned(),
        move |key| {
            if let Some(&(target, _, _)) = KINDS.iter().find(|k| k.1 == key) {
                tree.edit(|n| {
                    if !n.children.is_empty() && !container(target) {
                        return;
                    }
                    if target == Icon {
                        n.text = WIDGET_ICONS[0].into();
                    } else if n.kind == Icon {
                        n.text = String::new();
                    }
                    if target != Button {
                        n.icon = None;
                        n.action = WidgetAction::None;
                    }
                    n.kind = target;
                })
            }
        },
    );
    let style = signal(false);
    view()
        .gap_4()
        .child(
            section("条目内容")
                .trailing(labelled_button(
                    "调整样式",
                    "node-style",
                    "调整当前条目样式",
                    move || style.get(),
                    move || style.update(|v| *v = !*v),
                ))
                .child(
                    setting_row(palette, "类型", select_kind)
                        .stack_when_narrow()
                        .divided(true),
                )
                .child(when(
                    move || matches!(kind(), Text | Heading | Button | Progress),
                    move || {
                        form_field(
                            "node-text",
                            "显示文字",
                            None,
                            move || tree.read(|n| n.text.clone()),
                            move |v| tree.edit(|n| n.text = v.into()),
                        )
                    },
                ))
                .child(when(
                    move || matches!(kind(), Text | Heading | Button | Progress),
                    move || bindings("node-bind", move |s| tree.edit(|n| n.text.push_str(s))),
                ))
                .child(when(
                    move || kind() == Icon,
                    move || {
                        setting_row(
                            palette,
                            "图标",
                            ::ui::form::Choice::new("node-icon", "图标")
                                .stable_keys()
                                .icons(widget_icon_preview)
                                .render(
                                    palette,
                                    || WIDGET_ICONS.into_iter().map(widget_icon_item).collect(),
                                    move || tree.read(|n| n.text.clone()),
                                    move |v| tree.edit(|n| n.text = v.into()),
                                ),
                        )
                        .stack_when_narrow()
                        .divided(true)
                    },
                ))
                .child(when(
                    move || kind() == Button,
                    move || {
                        action(
                            "node-action",
                            "点击按钮",
                            move || tree.read(|n| n.action),
                            move |a| tree.edit(|n| n.action = a),
                        )
                    },
                )),
        )
        .child(when(move || style.get(), move || styles(tree, color)))
}

fn styles(tree: Tree, color: Signal<Option<(bool, u32)>>) -> impl IntoElement {
    let picker = move |fg, id, label| {
        let value = move || {
            tree.read(|n| {
                if fg {
                    n.style.foreground.clone()
                } else {
                    n.style.background.clone()
                }
            })
            .unwrap_or_else(|| {
                let p = tree
                    .item
                    .editor
                    .draft
                    .with(|c| lattide_desktop_shell::bar_palette(c.appearance()));
                format!("#{:06X}", if fg { p.text } else { p.base })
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
                move |value| color.set(value.map(|v| (fg, v))),
                move |s| {
                    tree.edit(|n| {
                        if fg {
                            n.style.foreground = Some(s)
                        } else {
                            n.style.background = Some(s)
                        }
                    })
                },
            ),
        )
        .divided(true)
    };
    section("条目样式")
        .child(picker(true, "node-foreground", "文字颜色"))
        .child(picker(false, "node-background", "背景颜色"))
        .child(::ui::setting::numeric_row_named(
            palette,
            "node-gap",
            "间距",
            (0., 16., 1.),
            " px",
            move || tree.read(|n| n.style.gap) as f64,
            move |v| tree.edit(|n| n.style.gap = v as u8),
        ))
        .child(::ui::setting::numeric_row_named(
            palette,
            "node-radius",
            "圆角",
            (0., 18., 1.),
            " px",
            move || tree.read(|n| n.style.radius) as f64,
            move |v| tree.edit(|n| n.style.radius = v as u8),
        ))
        .child(
            setting_row(
                palette,
                "默认样式",
                tool("node-reset", "恢复默认", move || {
                    tree.edit(|n| n.style = WidgetStyle::default())
                }),
            )
            .divided(true),
        )
}
