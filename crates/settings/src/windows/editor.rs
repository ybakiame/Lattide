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
    members: Members,
    editing: Signal<bool>,
    order: Signal<order::Order>,
}
#[derive(Clone, Copy)]
struct Members {
    base: Signal<Vec<WindowGroup>>,
    index: Signal<usize>,
    draft: Signal<WindowGroup>,
    error: Signal<String>,
    confirm: Signal<bool>,
}

impl Editor {
    fn select(self, index: usize) {
        self.members.index.set(index);
        self.members.draft.set(
            self.members
                .base
                .with(|g| g.get(index).cloned())
                .unwrap_or_default(),
        );
        self.members.confirm.set(false);
        self.members.error.set(String::new());
    }

    fn commit(self, remove: bool) {
        if remove && !self.members.confirm.get() {
            self.members.confirm.set(true);
            self.members
                .error
                .set("再次点击删除，已打开的窗口保持原位".into());
            return;
        }
        let mut groups = self.members.base.get();
        let i = self.members.index.get();
        if remove {
            if i >= groups.len() {
                return;
            }
            groups.remove(i);
        } else {
            let mut group = self.members.draft.get();
            group.name = group.name.trim().into();
            if i == groups.len() {
                groups.push(group);
            } else {
                groups[i] = group;
            }
        }
        match write(
            &lattide_config::path(),
            &self.members.base.get(),
            groups.clone(),
        ) {
            Err(e) => self.members.error.set(e),
            Ok(()) => {
                self.saved.set(groups);
                self.order.set(order::Order::Group);
                self.editing.set(false);
            }
        }
    }
}
impl Members {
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
    items: &[String],
    groups: &[WindowGroup],
    index: usize,
    draft: &WindowGroup,
) -> Vec<String> {
    let mut apps: Vec<_> = items
        .iter()
        .filter(|exe| {
            !exe.is_empty()
                && !groups
                    .iter()
                    .enumerate()
                    .any(|(i, g)| i != index && g.position(exe).is_some())
        })
        .cloned()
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

fn programs(m: Members, items: impl Fn() -> Vec<String> + Copy + 'static) -> impl IntoElement {
    let candidates = signal(Vec::<String>::new());
    effect(move || {
        let apps = {
            let v = items();
            m.base
                .with(|g| m.draft.with(|d| choices(&v, g, m.index.get(), d)))
        };
        if candidates.with_untracked(|old| *old != apps) {
            candidates.set(apps);
        }
    });
    dynamic(move || {
        let mut list = view().gap_2();
        let apps = candidates.get();
        if apps.is_empty() {
            list = list.child(text("暂无可选的运行中程序").text_color(move || palette().muted));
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
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("member-{i}"));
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
                            format!("member-up-{i}"),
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
                            format!("member-down-{i}"),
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
        members: Members {
            draft: signal(groups.first().cloned().unwrap_or_default()),
            base: signal(groups),
            index: signal(0),
            error: signal(String::new()),
            confirm: signal(false),
        },
    };
    let len = move || m.members.base.with(Vec::len);
    let edit = move || m.members.index.get() < len();
    let select = move |delta: isize| {
        m.select((m.members.index.get() as isize + delta).rem_euclid((len() + 1) as isize) as usize)
    };
    let nav = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(move || {
                if edit() {
                    format!("自动编组  {} / {}", m.members.index.get() + 1, len())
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
        .value(move || m.members.draft.with(|g| g.name.clone()))
        .auto_correct(false)
        .on_change(move |s: &str| m.members.draft.update(|g| g.name = s.into()));
    let mode = mode(m.members.draft);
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
                    text(move || format!("已选 {} 个", m.members.draft.with(|g| g.apps.len())))
                        .test_id("group-count")
                        .text_color(move || palette().muted),
                ),
        )
        .child(
            text(move || if m.members.draft.with(|g|g.tabbed) {
                "同一工作区打开两个成员后，只显示选中的窗口。标题排列跟随「布局 → 列标签」设置。"
            } else {
                "同一工作区打开两个成员后，上下排列并同时显示。空间不足时临时切换为列标签。"
            }).test_id("group-mode-hint")
                .text_size(scaled_text(14.))
                .text_color(move || palette().muted),
        )
        .child(programs(m.members, move|| items.with(|rows| rows.iter().map(|r|r.exe.clone()).collect())));
    view()
        .flex_1()
        .min_h_0()
        .px_4()
        .py_3()
        .gap_2()
        .child(scroll().flex_1().min_h_0().child(body))
        .child(when(
            move || !m.members.error.get().is_empty(),
            move || {
                text(move || m.members.error.get())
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
                        move || m.members.confirm.get(),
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

fn mode(draft: Signal<WindowGroup>) -> impl IntoElement {
    option_group(palette)
        .child(option_button(
            palette,
            "group-tabs",
            "标签页",
            move || draft.with(|g| g.tabbed),
            move || draft.update(|g| g.tabbed = true),
        ))
        .child(option_button(
            palette,
            "group-stack",
            "堆叠",
            move || !draft.with(|g| g.tabbed),
            move || draft.update(|g| g.tabbed = false),
        ))
}

pub(crate) fn auto_dialog(
    main: Signal<Config>,
    i: usize,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let groups = main.with_untracked(|c| c.window_groups.clone());
    let new = i == groups.len();
    let draft = signal(groups.get(i).cloned().unwrap_or_default());
    let error = signal(String::new());
    let m = Members {
        base: signal(groups),
        draft,
        index: signal(i),
        error,
        confirm: signal(false),
    };
    let manual = signal(String::new());
    let add = move || {
        let exe = manual.get_untracked().trim().to_owned();
        if let Err(e) = WindowGroup::validate_member(&exe) {
            error.set(e);
            return;
        }
        if draft.with(|g| g.position(&exe).is_some())
            || m.base.with(|v| {
                v.iter()
                    .enumerate()
                    .any(|(j, g)| j != i && g.position(&exe).is_some())
            })
        {
            error.set("该程序已在编组中".into());
            return;
        }
        m.toggle(&exe);
        manual.set(String::new());
    };
    let running = stored(
        lattide_control::desktop_layout()
            .unwrap_or_default()
            .displays
            .into_iter()
            .flat_map(|d| d.layout.windows)
            .filter_map(|r| lattide_control::window_executable(r.id))
            .collect::<Vec<_>>(),
    );
    let body = view()
        .gap_4()
        .child(
            section("编组方式")
                .child(
                    setting_row(
                        palette,
                        "编组名称",
                        field(
                            "auto-name",
                            "编组名称",
                            move || draft.with(|g| g.name.clone()),
                            move |s| draft.update(|g| g.name = s.into()),
                        ),
                    )
                    .divided(true),
                )
                .child(
                    setting_row(palette, "合并方式", mode(draft))
                        .help("同一工作区内至少两个程序打开时生效")
                        .divided(true),
                ),
        )
        .child(
            section("成员程序")
                .description("点击程序添加或移除，用箭头调整顺序。")
                .child(
                    view()
                        .gap_3()
                        .px_5()
                        .pb_4()
                        .child(
                            view()
                                .flex_row()
                                .gap_2()
                                .items_center()
                                .child(
                                    view().flex_1().min_w_0().child(
                                        ui_input(palette, "程序文件名")
                                            .test_id("auto-exe")
                                            .placeholder("例如 code.exe")
                                            .auto_correct(false)
                                            .value(move || manual.get())
                                            .on_change(move |s| manual.set(s.into()))
                                            .on_submit(move |_| add()),
                                    ),
                                )
                                .child(named_button("添加", "auto-append", || false, add)),
                        )
                        .child(programs(m, move || running.get())),
                ),
        );
    let apply = move || {
        if !manual.get().trim().is_empty() {
            add();
            if !manual.get().is_empty() {
                return;
            }
        }
        let mut list = m.base.get();
        let mut g = draft.get();
        g.name = g.name.trim().into();
        if new {
            list.push(g);
        } else {
            list[i] = g;
        }
        if let Err(e) = lattide_config::validate_window_groups(&list) {
            error.set(e);
            return;
        }
        main.update(|c| c.window_groups = list);
        close();
    };
    let footer = view()
        .flex_row()
        .gap_2()
        .items_center()
        .child(
            view().flex_1().min_w_0().child(
                text(move || error.get())
                    .test_id("auto-error")
                    .text_size(scaled_text(13.))
                    .text_color(move || palette().error),
            ),
        )
        .child(named_button("取消", "auto-cancel", || false, close))
        .child(named_button("确认", "auto-confirm", || true, apply));
    track_dialog();
    ::ui::chrome::editor_dialog(
        palette,
        "auto-dialog",
        if new { "新增编组" } else { "编辑编组" },
        body,
        footer,
        close,
    )
    .size(::ui::chrome::EditorSize::Wide)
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
    fn running_choices_deduplicate_windows_and_exclude_other_groups() {
        let mut draft = WindowGroup::default();
        draft.apps.push("manual.exe".into());
        let apps = ["Code.EXE", "B.exe", "b.exe", "a.exe", "manual.EXE"].map(String::from);
        assert_eq!(
            choices(&apps, &[group()], 1, &draft),
            ["manual.exe", "a.exe", "B.exe"]
        );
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
        app.wait_for_within("id:member-down-0", wait).unwrap();
        app.press("id:member-down-0").unwrap();
        app.wait_for_within("wt.exe，已选  1", wait).unwrap();
        app.press("id:member-first").unwrap();
        app.wait_for_within("已选 1 个", wait).unwrap();
        app.press("id:member-second").unwrap();
        app.wait_for_within("已选 2 个", wait).unwrap();
    }
}
