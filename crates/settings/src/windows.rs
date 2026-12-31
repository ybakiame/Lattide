//! Search across Lattide workspaces on the current Windows desktop.
mod dock;
mod editor;
pub(crate) use editor::auto_dialog;
mod order;
use crate::popup::{Dock, DockPosition};
use crate::ui::*;
use ::ui::{input::input as ui_input, scaled_text, search};
use lattide_control::{Activation, DesktopLayout, Entry, LayoutSubscription, window_label};
use nsh_core::prelude::*;
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
struct Item {
    entry: Entry,
    title: String,
    workspace: String,
    exe: String,
    section: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Column(usize),
    Floating,
    Minimized,
}
impl Item {
    fn group(&self) -> (usize, Group) {
        let r = &self.entry;
        (
            r.workspace,
            if r.minimized {
                Group::Minimized
            } else if r.floating {
                Group::Floating
            } else {
                Group::Column(r.column)
            },
        )
    }

    fn heading(&self) -> String {
        if let Some(section) = &self.section {
            return section.clone();
        }
        let r = &self.entry;
        let name = match self.group().1 {
            Group::Minimized => "已最小化".into(),
            Group::Floating => "浮动窗口".into(),
            Group::Column(i) if r.tabbed => format!("第 {} 列   ·   {} 个标签", i + 1, r.rows),
            Group::Column(i) if r.rows > 1 => format!("第 {} 列   ·   {} 个窗口", i + 1, r.rows),
            Group::Column(i) => format!("第 {} 列", i + 1),
        };
        format!("{}    /    {name}", self.workspace)
    }

    fn details(&self) -> String {
        let r = &self.entry;
        let mut parts = Vec::new();
        if self.section.is_some() {
            parts.push(self.workspace.clone());
        }
        if r.active {
            parts.push("布局焦点".into());
        }
        if r.expanded {
            parts.push("铺满".into());
        }
        if !r.minimized && !r.floating {
            if r.selected && (r.tabbed || r.rows > 1) {
                parts.push("已选中".into());
            }
            if r.tabbed {
                parts.push(format!("标签 {}/{}", r.row + 1, r.rows));
            } else if r.rows > 1 {
                parts.push(format!("第 {} 行", r.row + 1));
            }
        }
        parts.join("   ·   ")
    }
}

fn matches(item: &Item, query: &str, workspace: Option<usize>) -> bool {
    workspace.is_none_or(|i| item.entry.workspace == i)
        && (query.is_empty()
            || item.exe.to_lowercase().contains(query)
            || item.title.to_lowercase().contains(query)
            || item.workspace.to_lowercase().contains(query))
}

// Every page starts with a heading, including pages that continue a long column.
const ROWS: [(&str, &str); 6] = [
    ("window-first", "group-first"),
    ("window-second", "group-second"),
    ("window-third", "group-third"),
    ("window-fourth", "group-fourth"),
    ("window-fifth", "group-fifth"),
    ("window-sixth", "group-sixth"),
];
fn starts_group(rows: &[Item], index: usize, size: usize) -> bool {
    rows.get(index).is_some_and(|row| {
        index.is_multiple_of(size)
            || if row.section.is_some() {
                row.section != rows[index - 1].section
            } else {
                row.workspace != rows[index - 1].workspace || row.group() != rows[index - 1].group()
            }
    })
}

fn window_list(
    hits: Signal<Vec<Item>>,
    selected: Signal<usize>,
    compact: bool,
    size: impl Fn() -> usize + Copy + 'static,
    open: impl Fn(usize) + Copy + 'static,
) -> impl IntoElement {
    let mut list = view().gap_2();
    for (n, (id, group_id)) in ROWS.into_iter().enumerate() {
        let index = move || selected.get() / size() * size() + n;
        let cursor = move || selected.get() == index();
        let read =
            move |f: fn(&Item) -> String| hits.with(|v| v.get(index()).map(f).unwrap_or_default());
        let title = move || read(|r| r.title.clone());
        let heading = move || read(Item::heading);
        let details = move || read(Item::details);
        let marked = move || {
            hits.with(|v| {
                v.get(index()).is_some_and(|item| {
                    let r = &item.entry;
                    r.active || (r.selected && (r.tabbed || r.rows > 1))
                })
            })
        };
        list = list.child(when(
            move || n < size() && hits.with(|rows| starts_group(rows, index(), size())),
            move || {
                text(heading)
                    .test_id(group_id)
                    .pt(px(if n == 0 { 2. } else { 10. }))
                    .pb_1()
                    .px_1()
                    .truncate()
                    .text_size(scaled_text(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(move || palette().muted)
            },
        ));
        list = list.child(when(
            move || n < size() && hits.with(|v| index() < v.len()),
            move || {
                let leading = dock::leading(
                    move || {
                        hits.with(|rows| {
                            rows.get(index())
                                .map(|r| (&r.entry).into())
                                .unwrap_or(dock::LucideKind::Window)
                        })
                    },
                    cursor,
                );
                let note = move || {
                    if compact {
                        read(|r| {
                            let e = &r.entry;
                            if e.tabbed {
                                format!("标签 {}/{}", e.row + 1, e.rows)
                            } else if e.rows > 1 {
                                format!("第 {} 行", e.row + 1)
                            } else if e.expanded {
                                "铺满".into()
                            } else if e.active {
                                "当前".into()
                            } else {
                                String::new()
                            }
                        })
                    } else {
                        details()
                    }
                };
                search::result_row(palette, title, cursor, marked, Some(leading))
                    .test_id(id)
                    .spoken(move || format!("{}，{}，{}", heading(), title(), details()).into())
                    .gap(if compact { 8. } else { 16. })
                    .child(search::detail(palette, note, cursor, marked))
                    .on_press(move || open(index()))
            },
        ));
    }
    list
}

fn cursor_after_refresh(old: &[Item], index: usize, rows: &[Item], follow: bool) -> usize {
    let active = |items: &[Item]| {
        items
            .iter()
            .find(|i| i.entry.active)
            .map(|r| r.entry.instance)
    };
    if follow
        && active(old) != active(rows)
        && let Some(i) = rows.iter().position(|r| r.entry.active)
    {
        return i;
    }
    let previous = old.get(index).map(|r| r.entry.instance);
    rows.iter()
        .position(|r| Some(r.entry.instance) == previous)
        .unwrap_or_else(|| index.min(rows.len().saturating_sub(1)))
}

// Pinned title panels follow their own bar, even while another display
// holds focus. A detached owner must not fall back to a different monitor.
fn visible_entries(
    state: DesktopLayout,
    owner: Option<usize>,
) -> impl Iterator<Item = (usize, Entry)> {
    state
        .displays
        .into_iter()
        .enumerate()
        .filter(move |(_, d)| owner.is_none() || d.bar == owner)
        .flat_map(move |(i, d)| {
            d.layout
                .windows
                .into_iter()
                .filter(move |e| owner.is_none() || e.workspace == d.layout.current)
                .map(move |e| (i, e))
        })
}

pub fn panel(dock: Option<Dock>) -> impl IntoElement {
    let compact = dock.is_some();
    let position = signal(dock.map(|d| d.position).unwrap_or_default());
    let page_size = move || {
        if compact && !position.get().pinned() {
            3
        } else {
            ROWS.len()
        }
    };
    let groups = signal(Vec::new());
    watch_config(move |c| {
        if groups.with_untracked(|old| *old != c.window_groups) {
            groups.set(c.window_groups.clone());
        }
    });
    let order = signal(order::Order::Layout);
    let editing = signal(false);
    let win = nsh_core::element::desktop::current_window();
    let dismiss = win.clone();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| {
            if editing.get() {
                editing.set(false);
            } else {
                dismiss.close();
            }
        },
    );
    let config = lattide_config::open(&lattide_config::path())
        .ok()
        .and_then(|s| lattide_config::Config::parse(&s).ok());
    let filter = signal(None::<usize>);
    let query = signal(String::new());
    let error = signal(String::new());
    let items = signal(Vec::<Item>::new());
    let selected = signal(0usize);
    let slots = signal(9usize);
    let connected = signal(false);
    let feed = stored(None::<LayoutSubscription>);
    let snapshot = stored(DesktopLayout::default());
    let pending = stored(None::<Activation>);
    if let Some(d) = dock {
        d.follow(
            position,
            move || pending.with(|p| p.is_none()),
            move || {
                if editing.get() {
                    484.
                } else {
                    let base_height = if crate::popup::show_header(position.get()) {
                        264.
                    } else {
                        222.
                    };
                    base_height + items.with(|v| v.len().clamp(1, 3)) as f32 * 92.
                }
            },
        );
    }
    let retry = stored(Instant::now());
    let next_title = stored(Instant::now());
    let refresh = move || {
        if Instant::now() < retry.get() {
            return;
        }
        let result = feed.with(|sub| {
            if sub.is_none() {
                *sub = Some(LayoutSubscription::connect()?);
            }
            sub.as_mut().unwrap().poll()
        });
        let changed = match result {
            Err(_) => {
                feed.replace(None);
                retry.replace(Instant::now() + Duration::from_millis(500));
                if connected.get_untracked() {
                    connected.set(false);
                    pending.replace(None);
                    error.set(String::new());
                    snapshot.replace(DesktopLayout::default());
                    items.set(Vec::new());
                }
                return;
            }
            Ok(Some(state)) => {
                snapshot.replace(state);
                connected.set(true);
                true
            }
            Ok(None) => false,
        };
        if let Some(result) = pending.with(|p| p.as_ref().map(|a| snapshot.with(|s| a.finished(s))))
        {
            match result {
                Ok(true) => {
                    pending.replace(None);
                    if !position.get_untracked().pinned() {
                        win.close();
                        return;
                    }
                    error.set(String::new());
                }
                Err(message) => {
                    pending.replace(None);
                    error.set(message);
                }
                Ok(false) => {}
            }
        }
        // Title changes are local to the window and have no layout revision.
        if !changed && (!connected.get_untracked() || Instant::now() < next_title.get()) {
            return;
        }
        next_title.replace(Instant::now() + Duration::from_millis(900));
        let s = snapshot.get();
        let owner = dock.map(|d| d.owner);
        let current = owner
            .and_then(|id| s.displays.iter().find(|d| d.bar == Some(id)))
            .map_or(0, |d| d.layout.current);
        let n = s
            .displays
            .iter()
            .map(|d| {
                config.as_ref().map_or(9, |c| {
                    c.workspace_count(d.layout.current, &d.layout.counts())
                })
            })
            .max()
            .unwrap_or(9);
        let label_display = !compact && s.displays.len() > 1;
        let next: Vec<_> = visible_entries(s, owner)
            .map(|(display, entry)| {
                let i = entry.workspace;

                let name = config
                    .as_ref()
                    .map(|c| c.workspace_names[i].as_str())
                    .unwrap_or_default();
                let workspace = if name.is_empty() {
                    format!("工作区 {}", i + 1)
                } else {
                    format!("{}  {name}", i + 1)
                };
                let workspace = if label_display {
                    if display == 0 {
                        format!("主屏  ·  {workspace}")
                    } else {
                        format!("屏幕 {}  ·  {workspace}", display + 1)
                    }
                } else {
                    workspace
                };
                Item {
                    title: window_label(entry.id),
                    exe: items
                        .with_untracked(|old| {
                            old.iter()
                                .find(|r| {
                                    r.entry.instance == entry.instance
                                        && r.entry.id == entry.id
                                        && !r.exe.is_empty()
                                })
                                .map(|r| r.exe.clone())
                        })
                        .or_else(|| lattide_control::window_executable(entry.id))
                        .unwrap_or_default(),
                    section: None,
                    entry,
                    workspace,
                }
            })
            .collect();
        if compact && filter.get() != Some(current) {
            filter.set(Some(current));
            selected.set(0);
        } else if !compact && filter.get().is_some_and(|i| i >= n) {
            filter.set(None);
        }
        if slots.get() != n {
            slots.set(n);
        }
        if items.with(|v| v != &next) {
            items.set(next);
        }
    };
    refresh();
    set_interval(Duration::from_millis(50), refresh);
    let hits = signal(Vec::<Item>::new());
    effect(move || {
        let q = query.get().trim().to_lowercase();
        let ws = filter.get();
        let rows = items.with(|all| groups.with(|g| order.get().arrange(all, g, &q, ws)));
        // Keep the keyboard target attached to its HWND while columns change.
        let index = selected.get_untracked();
        let next = hits.with_untracked(|old| cursor_after_refresh(old, index, &rows, compact));
        hits.set(rows);
        selected.set(next);
    });
    let count = move || hits.with(Vec::len);
    let open = move |i: usize| {
        if editing.get() || pending.with(|p| p.is_some()) {
            return;
        }
        if let Some((id, instance)) =
            hits.with(|v| v.get(i).map(|r| (r.entry.id, r.entry.instance)))
        {
            match feed.with(|s| s.as_ref().map(|sub| sub.activate(id, instance))) {
                Some(Ok(request)) => {
                    pending.replace(Some(request));
                    error.set("正在切换窗口…".into());
                }
                Some(Err(message)) => error.set(message),
                None => {}
            }
        }
    };
    let pages = page_controls(
        selected,
        count,
        page_size,
        ["overview-prev", "overview-next"],
    );
    let input = ui_input(palette, "查找窗口")
        .auto_correct(false)
        .test_id("overview-query")
        .auto_focus(true)
        .placeholder(if compact {
            "搜索标题、程序或编组"
        } else {
            "搜索标题、程序、编组或工作区"
        })
        .large()
        .on_change(move |s: &str| {
            query.set(s.into());
            selected.set(0);
        })
        .on_submit(move |_: &str| open(selected.get()));
    let choose = move |ws| {
        filter.set(ws);
        selected.set(0);
    };
    let tabs = (!compact).then(|| {
        let mut tabs = option_group(palette).child(option_button(
            palette,
            "overview-all",
            "全部",
            move || filter.get().is_none(),
            move || choose(None),
        ));
        for (i, (label, id)) in ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .into_iter()
            .zip([
                "ws-one", "ws-two", "ws-three", "ws-four", "ws-five", "ws-six", "ws-seven",
                "ws-eight", "ws-nine",
            ])
            .enumerate()
        {
            tabs = tabs.child(when(
                move || i < slots.get(),
                move || {
                    option_button(
                        palette,
                        id,
                        label,
                        move || filter.get() == Some(i),
                        move || choose(Some(i)),
                    )
                },
            ));
        }
        view().flex_row().child(tabs).into_element()
    });
    let results = view()
        .child(window_list(hits, selected, compact, page_size, open))
        .child(when(
            move || count() == 0,
            move || {
                text(move || {
                    if connected.get() && compact && query.get().is_empty() {
                        "当前工作区没有窗口"
                    } else if connected.get() {
                        "没有匹配的窗口"
                    } else {
                        "正在等待 Lattide 管理器"
                    }
                })
                .test_id("overview-empty")
                .px_4()
                .py_6()
                .text_size(scaled_text(15.))
                .text_color(move || palette().muted)
            },
        ));
    view()
        .relative()
        .size_full()
        .bg(move || palette().background)
        .child(if compact {
            when(
                move || crate::popup::show_header(position.get()),
                move || dock::toolbar(position, filter),
            )
            .into_element()
        } else {
            title_bar("窗口概览").into_element()
        })
        .child(
            view()
                .flex_1()
                .min_h_0()
                .style_when(move || editing.get(), |s| s.hidden())
                .child(search::body(
                    input,
                    Some(
                        view()
                            .gap_2()
                            .children(tabs)
                            .child(order::controls(order, editing))
                            .into_element(),
                    ),
                    results,
                ))
                .child(search::footer(
                    palette,
                    move || {
                        if !connected.get() {
                            "连接后会自动刷新".into()
                        } else if compact && error.get().is_empty() {
                            format!("{} 个窗口  ·  Enter 切换", count())
                        } else if error.get().is_empty() {
                            format!("{} 个窗口  ·  ↑ ↓ 选择  ·  Enter 切换", count())
                        } else {
                            error.get()
                        }
                    },
                    pages,
                )),
        )
        .child(when(
            move || editing.get(),
            move || editor::panel(items, groups, editing, order),
        ))
        .child(crate::popup::accent_line(move || {
            compact && crate::popup::show_line()
        }))
}

#[test]
fn overview_sees_all_outputs_but_title_panels_follow_their_own_bar() {
    let state = DesktopLayout {
        active: 0,
        displays: (1..=2)
            .map(|n| lattide_control::DisplayLayout {
                id: lattide_control::DisplayId::new(n).unwrap(),
                bar: Some(n as usize),
                layout: lattide_control::Layout {
                    current: n as usize - 1,
                    windows: (0..=1)
                        .map(|workspace| Entry {
                            workspace,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                },
            })
            .collect(),
    };
    let entries = |owner| {
        visible_entries(state.clone(), owner)
            .map(|(i, e)| (i, e.workspace))
            .collect::<Vec<_>>()
    };
    assert_eq!(entries(None), [(0, 0), (0, 1), (1, 0), (1, 1)]);
    assert_eq!(entries(Some(2)), [(1, 1)]);
    assert!(entries(Some(3)).is_empty());
}

#[test]
fn overview_separates_identical_columns_across_screens() {
    let first = Item {
        entry: Entry::default(),
        workspace: "主屏  ·  工作区 1".into(),
        title: "窗口".into(),
        exe: String::new(),
        section: None,
    };
    let mut second = first.clone();
    second.workspace = "屏幕 2  ·  工作区 1".into();
    assert!(matches(&second, "屏幕 2", Some(0)));
    assert!(starts_group(&[first, second], 1, 6));
}

#[test]
fn overview_filters_by_workspace_and_title() {
    let item = Item {
        entry: Entry {
            workspace: 2,
            tabbed: true,
            row: 2,
            rows: 4,
            selected: true,
            ..Default::default()
        },
        title: "Terminal - Cargo".into(),
        workspace: "3 编译".into(),
        exe: "wt.exe".into(),
        section: None,
    };
    assert!(matches(&item, "terminal", Some(2)));
    assert!(!matches(&item, "cargo", Some(1)));
    assert!(matches(&item, "编译", None));
    assert_eq!(item.heading(), "3 编译    /    第 1 列   ·   4 个标签");
    assert_eq!(item.details(), "已选中   ·   标签 3/4");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tab(id: usize, row: usize) -> Item {
        Item {
            entry: Entry {
                id,
                instance: id,
                tabbed: true,
                row,
                rows: 2,
                selected: row == 0,
                ..Default::default()
            },
            title: format!("Window {id}"),
            workspace: "Code".into(),
            exe: format!("app{id}.exe"),
            section: None,
        }
    }

    #[test]
    fn orders_filter_and_group_across_workspaces_without_changing_the_target() {
        use order::Order;
        let mut rows = vec![tab(3, 0), tab(1, 0), tab(2, 0), tab(4, 0)];
        rows[3].exe = "APP2.exe".into();
        rows[3].entry.workspace = 1;
        let groups = vec![lattide_config::WindowGroup {
            name: "Dev".into(),
            apps: vec!["app2.exe".into(), "App1.exe".into()],
            tabbed: true,
        }];
        let ids = |rows: &[Item]| rows.iter().map(|r| r.entry.id).collect::<Vec<_>>();
        let sorted = Order::Group.arrange(&rows, &groups, "", None);
        assert_eq!(ids(&sorted), [2, 1, 4, 3]);
        assert_eq!(sorted[0].heading(), "Dev");
        assert_eq!(sorted[3].heading(), "未编组");
        assert_eq!(cursor_after_refresh(&rows, 0, &sorted, true), 3);
        assert_eq!(
            ids(&Order::Layout.arrange(&rows, &groups, "dev", Some(0))),
            [1, 2]
        );
        assert_eq!(
            ids(&Order::Title.arrange(&rows, &groups, "", None)),
            [1, 2, 3, 4]
        );
        let programs = Order::Program.arrange(&rows, &groups, "app2", None);
        assert_eq!(ids(&programs), [2, 4]);
        assert!(!starts_group(&programs, 1, 3));
        assert!(starts_group(&programs, 1, 1));
    }

    #[test]
    fn switcher_follows_active_but_keeps_explicit_choice_and_discards_closed_instances() {
        let mut rows = vec![tab(1, 0), tab(2, 1), tab(3, 0)];
        rows[1].entry.active = true;
        assert_eq!(cursor_after_refresh(&[], 0, &rows, true), 1);
        let mut next = rows.clone();
        next.swap(0, 2);
        assert_eq!(cursor_after_refresh(&rows, 0, &next, true), 2);
        next[1].entry.active = false;
        next[2].entry.active = true;
        assert_eq!(cursor_after_refresh(&rows, 2, &next, true), 2);
        assert_eq!(cursor_after_refresh(&rows, 2, &next, false), 0);
        next.remove(2);
        assert_eq!(cursor_after_refresh(&rows, 2, &next[..1], true), 0);
        assert_eq!(cursor_after_refresh(&rows, 2, &[], true), 0);
    }

    #[test]
    fn group_breaks_on_column_workspace_layer_and_page() {
        let mut rows = vec![
            tab(1, 0),
            tab(2, 1),
            tab(3, 0),
            tab(4, 0),
            tab(5, 0),
            tab(6, 0),
            tab(7, 0),
            tab(8, 0),
        ];
        rows[2].entry.column = 1;
        rows[3].entry.column = 1;
        for item in &mut rows[3..] {
            item.entry.workspace = 1;
        }
        for item in &mut rows[4..] {
            item.entry.floating = true;
        }
        rows[7].entry.minimized = true;
        let groups: Vec<_> = (0..=rows.len())
            .filter(|&i| starts_group(&rows, i, ROWS.len()))
            .collect();
        assert_eq!(groups, [0, 2, 3, 4, 6, 7]);
    }

    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("overview-harness")
            .content(|| {
                let mut active = tab(3, 0);
                active.entry.column = 1;
                active.entry.active = true;
                let items = signal(vec![tab(1, 0), tab(2, 1), active]);
                let cursor = signal(0);
                window_list(
                    items,
                    cursor,
                    false,
                    || ROWS.len(),
                    move |i| {
                        cursor.set(i);
                        items.update(|rows| {
                            for (index, item) in rows.iter_mut().enumerate() {
                                item.entry.active = index == i;
                                if item.entry.column == 0 {
                                    item.entry.selected = index == i;
                                }
                            }
                        });
                    },
                )
            })
            .into_element()
    }

    #[test]
    fn group_headings_and_current_tab_refresh() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(600.), px(440.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:group-first", wait).unwrap();
        app.wait_for_within("id:group-third", wait).unwrap();
        app.wait_for_within("已选中   ·   标签 1/2", wait).unwrap();
        app.press("id:window-second").unwrap();
        app.wait_for_within("布局焦点   ·   已选中   ·   标签 2/2", wait)
            .unwrap();
    }
}
