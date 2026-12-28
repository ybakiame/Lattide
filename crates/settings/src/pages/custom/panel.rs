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

fn outline(nodes: &[WidgetNode], prefix: &mut Vec<usize>, out: &mut Vec<SelectItem>) {
    for (i, n) in nodes.iter().enumerate() {
        prefix.push(i);
        let pos = key(prefix);
        let kind = KINDS.iter().find(|k| k.0 == n.kind).unwrap().2;
        let caption: String = n.text.chars().take(18).collect();
        out.push(SelectItem::new(
            pos.clone(),
            format!("{pos}  {kind}  {caption}"),
        ));
        outline(&n.children, prefix, out);
        prefix.pop();
    }
}

#[derive(Clone, Copy)]
struct Tree {
    item: Instance,
    path: Signal<Vec<usize>>,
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
    /// A structural change commits the new selection only with a valid tree.
    fn change(self, edit: impl FnOnce(&mut Vec<WidgetNode>, &mut Vec<usize>)) {
        let mut next = self.path.get();
        self.item.edit(|w| {
            let mut candidate = w.clone();
            edit(&mut candidate.panel, &mut next);
            if let Err(e) = candidate.validate() {
                self.error.set(e);
                return;
            }
            self.error.set(String::new());
            w.panel = candidate.panel;
            self.path.set(next);
        });
    }
    fn add(self, child: bool) {
        self.change(|root, p| {
            if !child {
                p.pop();
            }
            if let Some(list) = children(root, p) {
                p.push(list.len());
                list.push(WidgetNode {
                    text: "新条目".into(),
                    ..Default::default()
                });
            }
        });
    }
    fn remove(self) {
        self.change(|root, p| {
            if let Some(i) = p.pop()
                && let Some(list) = children(root, p)
                && i < list.len()
            {
                list.remove(i);
                if !list.is_empty() {
                    p.push(i.min(list.len() - 1));
                }
            }
        });
    }
    fn shift(self, delta: isize) {
        self.change(|root, path| {
            if let Some((i, parent)) = path.split_last_mut()
                && let Some(list) = children(root, parent)
                && let Some(j) = i.checked_add_signed(delta).filter(|&j| j < list.len())
                && *i < list.len()
            {
                list.swap(*i, j);
                *i = j;
            }
        });
    }
    fn outdent(self) {
        self.change(|root, p| {
            let Some(i) = p.pop() else { return };
            let Some((parent, ancestors)) = p.split_last_mut() else {
                return;
            };
            if let Some(list) = children(root, ancestors)
                && let Some(n) = list.get_mut(*parent)
                && i < n.children.len()
            {
                let child = n.children.remove(i);
                *parent += 1;
                list.insert(*parent, child);
            }
        });
    }
    fn indent(self) {
        self.change(|root, p| {
            if let Some((i, parent)) = p.split_last_mut()
                && let Some(list) = children(root, parent)
                && *i > 0
                && *i < list.len()
                && container(list[*i - 1].kind)
            {
                let child = list.remove(*i);
                *i -= 1;
                let children = &mut list[*i].children;
                p.push(children.len());
                children.push(child);
            }
        });
    }
}

pub(super) fn editor(item: Instance) -> impl IntoElement {
    let tree = Tree {
        item,
        path: signal(vec![0]),
        error: signal(String::new()),
    };
    let path = tree.path;
    let has_node = move || tree.read(|_| true);
    effect(move || {
        if !has_node() && item.read(|w| !w.panel.is_empty()) {
            path.set(vec![0]);
        }
    });
    let choices = move || {
        item.read(|w| {
            let mut out = Vec::new();
            outline(&w.panel, &mut vec![], &mut out);
            out
        })
    };
    let pick = move || {
        choice(
            "node-select",
            "面板条目",
            choices,
            move || path.with(|p| key(p)),
            move |s| {
                if let Some(p) = s
                    .split('.')
                    .map(|n| n.parse::<usize>().ok()?.checked_sub(1))
                    .collect::<Option<Vec<_>>>()
                {
                    path.set(p);
                }
            },
        )
    };
    let preview = dynamic(move || {
        let widget = item.editor.draft.with(|c| c.custom(item.id).cloned());
        match widget {
            Some(widget) => untracked(|| crate::popup::custom::preview(widget).into_element()),
            None => view().into_element(),
        }
    });
    view()
        .gap_4()
        .child(
            section("弹窗与侧栏")
                .description("示例数据 · 预览中的按钮不会触发操作")
                .child(view().px_5().pb_4().child(preview)),
        )
        .child(
            section("面板条目")
                .description("横排、竖排与列表可添加子项。")
                .trailing(tool("node-add", "添加条目", move || tree.add(false)))
                .child(when(
                    move || !tree.error.with(String::is_empty),
                    move || {
                        text(move || tree.error.get())
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().error)
                            .px_5()
                            .pb_3()
                    },
                ))
                .child(when(has_node, move || {
                    setting_row(palette, "当前条目", pick()).divided(true)
                }))
                .child(when(has_node, move || positions(tree))),
        )
        .child(when(has_node, move || fields(tree)))
}

fn positions(tree: Tree) -> impl IntoElement {
    let container_selected = move || tree.read(|n| container(n.kind));
    let positions = move || {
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
    let move_buttons = view()
        .flex_1()
        .min_w_0()
        .items_center()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .justify_end()
        .child(when(container_selected, move || {
            tool("node-child", "添加子项", move || tree.add(true))
        }))
        .child(when(
            move || positions().0,
            move || {
                icon::action(
                    palette,
                    "node-up",
                    "上移",
                    icon::Lucide::ArrowUp,
                    move || tree.shift(-1),
                )
            },
        ))
        .child(when(
            move || positions().1,
            move || {
                icon::action(
                    palette,
                    "node-down",
                    "下移",
                    icon::Lucide::ArrowDown,
                    move || tree.shift(1),
                )
            },
        ))
        .child(when(
            move || positions().2,
            move || tool("node-indent", "移入上一项", move || tree.indent()),
        ))
        .child(when(
            move || tree.path.with(|p| p.len() > 1),
            move || tool("node-outdent", "移出一层", move || tree.outdent()),
        ))
        .child(
            command(palette, "移除条目")
                .variant(ButtonVariant::Danger)
                .test_id("node-remove")
                .on_press(move || tree.remove()),
        );
    view()
        .flex_row()
        .gap_4()
        .items_center()
        .px_5()
        .py_3p5()
        .border_t_1()
        .border_color(move || palette().hairline)
        .child(
            text("排列")
                .text_size(scaled_text(15.))
                .text_color(move || palette().text),
        )
        .child(move_buttons)
}

fn fields(tree: Tree) -> impl IntoElement {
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
                .child(setting_row(palette, "类型", select_kind).divided(true))
                .child(when(
                    move || matches!(kind(), Text | Heading | Button | Progress),
                    move || {
                        setting_row(
                            palette,
                            "显示文字",
                            field(
                                "node-text",
                                "显示文字",
                                move || tree.read(|n| n.text.clone()),
                                move |v| tree.edit(|n| n.text = v.into()),
                            ),
                        )
                        .divided(true)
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
        .child(when(move || style.get(), move || styles(tree)))
}

fn styles(tree: Tree) -> impl IntoElement {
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
                |_| {},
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
