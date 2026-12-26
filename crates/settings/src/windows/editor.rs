use super::*;
use ::ui::icon::{self, Lucide};
use lattide_config::{Config, WindowGroup};
use std::path::Path;

fn write(path: &Path, base: &[WindowGroup], groups: Vec<WindowGroup>) -> Result<(), String> {
    let source = lattide_config::open(path)?;
    let mut config = Config::parse(&source)?;
    if config.window_groups != base {
        return Err("编组已在别处更改，请返回后重新编辑".into());
    }
    config.window_groups = groups;
    lattide_config::save(path, &source, &config)?;
    Ok(())
}

#[derive(Clone, Copy)]
struct Editor {
    saved: Signal<Vec<WindowGroup>>,
    base: Signal<Vec<WindowGroup>>,
    index: Signal<usize>,
    draft: Signal<WindowGroup>,
    error: Signal<String>,
    confirm: Signal<bool>,
    editing: Signal<bool>,
    order: Signal<order::Order>,
}

impl Editor {
    fn select(self, index: usize) {
        self.index.set(index);
        self.draft.set(
            self.base
                .with(|g| g.get(index).cloned())
                .unwrap_or_default(),
        );
        self.confirm.set(false);
        self.error.set(String::new());
    }

    fn commit(self, remove: bool) {
        if remove && !self.confirm.get() {
            self.confirm.set(true);
            self.error.set("再次点击删除，已打开的窗口保持原位".into());
            return;
        }
        let mut groups = self.base.get();
        let i = self.index.get();
        if remove {
            if i >= groups.len() {
                return;
            }
            groups.remove(i);
        } else {
            let mut group = self.draft.get();
            group.name = group.name.trim().into();
            if i == groups.len() {
                groups.push(group);
            } else {
                groups[i] = group;
            }
        }
        match write(&lattide_config::path(), &self.base.get(), groups.clone()) {
            Err(e) => self.error.set(e),
            Ok(()) => {
                self.saved.set(groups);
                self.order.set(order::Order::Group);
                self.editing.set(false);
            }
        }
    }

    fn shift(self, index: usize, up: bool) {
        self.confirm.set(false);
        self.error.set(String::new());
        self.draft.update(|g| {
            let other = if up {
                index.saturating_sub(1)
            } else {
                index + 1
            };
            if index < g.apps.len() && other < g.apps.len() {
                g.apps.swap(index, other);
            }
        });
    }

    fn toggle(self, exe: &str) {
        self.error.set(String::new());
        self.confirm.set(false);
        self.draft.update(|g| {
            if let Some(i) = g.position(exe) {
                g.apps.remove(i);
            } else {
                g.apps.push(exe.into());
            }
        });
    }
}

// Include saved members even when the application is closed. All windows
// for the same executable share a single choice in the editor.
fn choices(
    items: &[Item],
    groups: &[WindowGroup],
    index: usize,
    draft: &WindowGroup,
) -> Vec<String> {
    let mut apps: Vec<_> = items
        .iter()
        .map(|r| r.exe.clone())
        .filter(|exe| {
            !exe.is_empty()
                && !groups
                    .iter()
                    .enumerate()
                    .any(|(i, g)| i != index && g.position(exe).is_some())
        })
        .collect();
    if let Some(g) = groups.get(index) {
        apps.extend(g.apps.iter().cloned());
    }
    apps.sort_by_cached_key(|app| app.to_ascii_lowercase());
    apps.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    apps.retain(|app| draft.position(app).is_none());
    let mut selected = draft.apps.clone();
    selected.extend(apps);
    selected
}

fn programs(m: Editor, items: Signal<Vec<Item>>) -> impl IntoElement {
    let candidates = signal(Vec::<String>::new());
    effect(move || {
        let apps = items.with(|v| {
            m.base
                .with(|g| m.draft.with(|d| choices(v, g, m.index.get(), d)))
        });
        if candidates.with_untracked(|old| *old != apps) {
            candidates.set(apps);
        }
    });
    dynamic(move || {
        let mut list = view().gap_2();
        let apps = candidates.get();
        if apps.is_empty() {
            list = list.child(
                text("没有可选程序，请打开尚未编组的应用").text_color(move || palette().muted),
            );
        }
        for (i, exe) in apps.into_iter().enumerate() {
            let exe = stored(exe);
            let position = move || m.draft.with(|g| exe.with(|app| g.position(app)));
            let selected = move || position().is_some();
            let note = move || {
                position()
                    .map(|p| format!("已选  {}", p + 1))
                    .unwrap_or_else(|| "添加".into())
            };
            let id = [
                "member-first",
                "member-second",
                "member-third",
                "member-fourth",
                "member-fifth",
                "member-sixth",
            ]
            .get(i)
            .copied()
            .unwrap_or("member-more");
            let row = view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    view().flex_1().min_w_0().child(
                        search::result_row(palette, move || exe.get(), selected, selected, None)
                            .test_id(id)
                            .spoken(move || format!("{}，{}", exe.get(), note()).into())
                            .child(search::detail(palette, note, selected, selected))
                            .on_press(move || exe.with(|app| m.toggle(app))),
                    ),
                )
                .child(when(
                    move || position().is_some_and(|p| p > 0),
                    move || {
                        icon::action(
                            palette,
                            "member-up",
                            "上移程序",
                            Lucide::ArrowUp,
                            move || m.shift(i, true),
                        )
                    },
                ))
                .child(when(
                    move || position().is_some_and(|p| m.draft.with(|d| p + 1 < d.apps.len())),
                    move || {
                        icon::action(
                            palette,
                            "member-down",
                            "下移程序",
                            Lucide::ArrowDown,
                            move || m.shift(i, false),
                        )
                    },
                ));
            list = list.child(row);
        }
        list.into_element()
    })
}

pub(super) fn panel(
    items: Signal<Vec<Item>>,
    saved: Signal<Vec<WindowGroup>>,
    editing: Signal<bool>,
    order: Signal<order::Order>,
) -> impl IntoElement {
    let groups = saved.get_untracked();
    let m = Editor {
        saved,
        editing,
        order,
        draft: signal(groups.first().cloned().unwrap_or_default()),
        base: signal(groups),
        index: signal(0),
        error: signal(String::new()),
        confirm: signal(false),
    };
    let len = move || m.base.with(Vec::len);
    let edit = move || m.index.get() < len();
    let select = move |delta: isize| {
        m.select((m.index.get() as isize + delta).rem_euclid((len() + 1) as isize) as usize)
    };
    let nav = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(move || {
                if edit() {
                    format!("自动编组  {} / {}", m.index.get() + 1, len())
                } else {
                    "新建自动编组".into()
                }
            })
            .test_id("group-index")
            .flex_1()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || palette().text),
        )
        .child(when(
            move || len() > 0,
            move || {
                view()
                    .flex_row()
                    .gap_1()
                    .child(labelled_button(
                        "上一组",
                        "group-prev",
                        "上一组",
                        || false,
                        move || select(-1),
                    ))
                    .child(labelled_button(
                        "下一组",
                        "group-next",
                        "下一组",
                        || false,
                        move || select(1),
                    ))
                    .child(labelled_button(
                        "新建",
                        "group-new",
                        "新建编组",
                        || false,
                        move || m.select(len()),
                    ))
            },
        ));
    let name = ui_input(palette, "编组名称")
        .test_id("group-name")
        .placeholder("编组名称，例如 开发")
        .value(move || m.draft.with(|g| g.name.clone()))
        .auto_correct(false)
        .on_change(move |s: &str| m.draft.update(|g| g.name = s.into()));
    let mode = option_group(palette)
        .child(option_button(
            palette,
            "group-tabs",
            "列标签",
            move || m.draft.with(|g| g.tabbed),
            move || m.draft.update(|g| g.tabbed = true),
        ))
        .child(option_button(
            palette,
            "group-stack",
            "上下平铺",
            move || !m.draft.with(|g| g.tabbed),
            move || m.draft.update(|g| g.tabbed = false),
        ));
    let body = view()
        .gap_2()
        .child(nav)
        .child(name)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(mode)
                .child(
                    text(move || format!("已选 {} 个", m.draft.with(|g| g.apps.len())))
                        .test_id("group-count")
                        .text_color(move || palette().muted),
                ),
        )
        .child(
            text(move || if m.draft.with(|g|g.tabbed) {
                "同一工作区打开两个成员后，只显示选中的窗口。标题排列跟随「窗口 → 列标签」设置。"
            } else {
                "同一工作区打开两个成员后，上下排列并同时显示。空间不足时临时切换为列标签。"
            }).test_id("group-mode-hint")
                .text_size(scaled_text(14.))
                .text_color(move || palette().muted),
        )
        .child(programs(m, items));
    view()
        .flex_1()
        .min_h_0()
        .px_4()
        .py_3()
        .gap_2()
        .child(scroll().flex_1().min_h_0().child(body))
        .child(when(
            move || !m.error.get().is_empty(),
            move || {
                text(move || m.error.get())
                    .test_id("group-error")
                    .text_size(scaled_text(14.))
                    .text_color(move || palette().text)
            },
        ))
        .child(
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .child(when(edit, move || {
                    labelled_button(
                        "删除",
                        "group-delete",
                        "删除编组",
                        move || m.confirm.get(),
                        move || m.commit(true),
                    )
                }))
                .child(view().flex_1())
                .child(labelled_button(
                    "取消",
                    "group-cancel",
                    "取消编辑",
                    || false,
                    move || editing.set(false),
                ))
                .child(labelled_button(
                    "保存",
                    "group-save",
                    "保存编组",
                    || true,
                    move || m.commit(false),
                )),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> WindowGroup {
        WindowGroup {
            name: "开发".into(),
            apps: vec!["code.exe".into(), "wt.exe".into()],
            tabbed: false,
        }
    }

    #[test]
    fn save_preserves_external_edits_and_rejects_stale_group_drafts() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.toml");
        std::fs::write(&path, "# keep\ngap = 11\ncolumn_width = 55\nbar = true\n").unwrap();
        let groups = vec![group()];
        write(&path, &[], groups.clone()).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# keep"));
        let c = Config::parse(&saved).unwrap();
        assert_eq!((c.gap, c.column_width), (11, 55));
        assert_eq!(c.window_groups, groups);
        assert!(write(&path, &[], Vec::new()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), saved);
        write(&path, &groups, Vec::new()).unwrap();
        assert!(
            Config::parse(&std::fs::read_to_string(path).unwrap())
                .unwrap()
                .window_groups
                .is_empty()
        );
    }

    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("groups-harness")
            .content(|| {
                let items = signal(vec![]);
                panel(
                    items,
                    signal(vec![group()]),
                    signal(true),
                    signal(order::Order::Layout),
                )
            })
            .into_element()
    }
    #[test]
    fn closed_members_can_be_reordered_removed_and_selected_again() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(388.), px(484.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:member-down", wait).unwrap();
        app.press("id:member-down").unwrap();
        app.wait_for_within("wt.exe，已选  1", wait).unwrap();
        app.press("id:member-first").unwrap();
        app.wait_for_within("已选 1 个", wait).unwrap();
        app.press("id:member-second").unwrap();
        app.wait_for_within("已选 2 个", wait).unwrap();
    }
}
