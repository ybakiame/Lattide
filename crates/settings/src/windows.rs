//! Search across Lattide workspaces on the current Windows desktop.
use crate::ui::*;
use ::ui::{motion, scaled_text};
use lattide_control::{Entry, layout, window_label};
use nsh_core::prelude::*;
use std::time::Duration;

#[derive(Clone, PartialEq)]
struct Item {
    entry: Entry,
    title: String,
    workspace: String,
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
        if r.active {
            parts.push("已聚焦".into());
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
fn starts_group(rows: &[Item], index: usize) -> bool {
    rows.get(index).is_some_and(|row| {
        index.is_multiple_of(ROWS.len()) || row.group() != rows[index - 1].group()
    })
}

fn window_list(
    hits: Signal<Vec<Item>>,
    selected: Signal<usize>,
    open: impl Fn(usize) + Copy + 'static,
) -> impl IntoElement {
    let mut list = view().gap_2();
    for (n, (id, group_id)) in ROWS.into_iter().enumerate() {
        let index = move || selected.get() / ROWS.len() * ROWS.len() + n;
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
        let color = move || {
            let p = palette();
            if cursor() { p.on_primary } else { p.text }
        };
        let fill = move || {
            let p = palette();
            if cursor() {
                p.primary
            } else if marked() {
                p.tinted(p.primary)
            } else {
                p.panel
            }
        };
        list = list.child(when(
            move || hits.with(|rows| starts_group(rows, index())),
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
            move || hits.with(|v| index() < v.len()),
            move || {
                nsh_base::button()
                    .test_id(id)
                    .accessibility_label(move || {
                        Some(format!("{}，{}，{}", heading(), title(), details()).into())
                    })
                    .selected(cursor)
                    .flex_row()
                    .items_center()
                    .gap_4()
                    .h(px(46.))
                    .px_4()
                    .rounded_lg()
                    .border_1()
                    .border_color(move || {
                        let p = palette();
                        if cursor() {
                            p.primary
                        } else if marked() {
                            p.primary.opacity(0.4)
                        } else {
                            p.hairline
                        }
                    })
                    .bg(fill)
                    .transition_colors()
                    .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
                    .hover(move |s| s.bg(move || palette().hover(fill())))
                    .active(move |s| s.bg(move || palette().press(fill())))
                    .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
                    .child(
                        text(title)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(scaled_text(15.5))
                            .text_color(color),
                    )
                    .child(
                        text(details)
                            .text_size(scaled_text(13.5))
                            .text_color(move || {
                                let p = palette();
                                if cursor() {
                                    p.on_primary
                                } else if marked() {
                                    p.primary
                                } else {
                                    p.muted
                                }
                            }),
                    )
                    .on_press(move || open(index()))
            },
        ));
    }
    list
}

pub fn panel() -> impl IntoElement {
    load_theme();
    let win = nsh_core::element::desktop::current_window();
    on_key("escape", move |_| win.close());
    let config = lattide_config::open(&lattide_config::path())
        .ok()
        .and_then(|s| lattide_config::Config::parse(&s).ok());
    let filter = signal(None::<usize>);
    let query = signal(String::new());
    let error = signal(String::new());
    let items = signal(Vec::<Item>::new());
    let selected = signal(0usize);
    let slots = signal(9usize);
    let refresh = move || {
        let Some(s) = layout() else {
            error.set("正在等待 Lattide 管理器".into());
            items.set(Vec::new());
            return;
        };
        let mut totals = [0usize; 9];
        let next: Vec<_> = s
            .windows
            .into_iter()
            .map(|entry| {
                let i = entry.workspace;
                totals[i] += 1;
                let name = config
                    .as_ref()
                    .map(|c| c.workspace_names[i].as_str())
                    .unwrap_or_default();
                let workspace = if name.is_empty() {
                    format!("工作区 {}", i + 1)
                } else {
                    format!("{}  {name}", i + 1)
                };
                Item {
                    title: window_label(entry.id),
                    entry,
                    workspace,
                }
            })
            .collect();
        let n = config
            .as_ref()
            .map_or(9, |c| c.workspace_count(s.current, &totals));
        if filter.get().is_some_and(|i| i >= n) {
            filter.set(None);
        }
        if slots.get() != n {
            slots.set(n);
        }
        if items.with(|v| v != &next) {
            items.set(next);
        }
        if error.with(|e| e.starts_with("正在等待")) {
            error.set(String::new());
        }
    };
    refresh();
    set_interval(Duration::from_millis(700), refresh);
    let hits = signal(Vec::<Item>::new());
    effect(move || {
        let q = query.get().trim().to_lowercase();
        let ws = filter.get();
        let rows: Vec<_> = items.with(|all| {
            all.iter()
                .filter(|row| matches(row, &q, ws))
                .cloned()
                .collect()
        });
        // Keep the keyboard target attached to its HWND while columns change.
        let index = selected.get_untracked();
        let previous = hits.with_untracked(|v| v.get(index).map(|row| row.entry.id));
        let next = rows
            .iter()
            .position(|r| Some(r.entry.id) == previous)
            .unwrap_or_else(|| index.min(rows.len().saturating_sub(1)));
        hits.set(rows);
        selected.set(next);
    });
    let count = move || hits.with(Vec::len);
    let step = move |d: isize| {
        selected.update(|i| *i = i.saturating_add_signed(d).min(count().saturating_sub(1)))
    };
    let open = move |i: usize| {
        if let Some(id) = hits.with(|v| v.get(i).map(|r| r.entry.id)) {
            match lattide_control::activate(id) {
                Ok(()) => nsh_core::element::desktop::current_window().close(),
                Err(message) => error.set(message),
            }
        }
    };
    on_key("down", move |_| step(1));
    on_key("up", move |_| step(-1));
    on_key("pagedown", move |_| step(ROWS.len() as isize));
    on_key("pageup", move |_| step(-(ROWS.len() as isize)));
    let input = nsh_base::input()
        .test_id("overview-query")
        .auto_focus(true)
        .label(|| SharedString::from("查找窗口"))
        .placeholder("搜索窗口标题或工作区名称")
        .on_change(move |s: &str| {
            query.set(s.into());
            selected.set(0);
        })
        .on_submit(move |_: &str| open(selected.get()))
        .h(px(48.))
        .px_4()
        .rounded_xl()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || palette().border)
        .focus(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .text_color(move || palette().text)
        .text_size(scaled_text(16.));
    let choose = move |ws| {
        filter.set(ws);
        selected.set(0);
    };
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
            "ws-one", "ws-two", "ws-three", "ws-four", "ws-five", "ws-six", "ws-seven", "ws-eight",
            "ws-nine",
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
    let list = window_list(hits, selected, open);
    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("窗口概览"))
        .child(
            view()
                .px_6()
                .pt_5()
                .pb_3()
                .gap_4()
                .flex_1()
                .min_h_0()
                .child(input)
                .child(view().flex_row().child(tabs))
                .child(scroll().flex_1().min_h_0().child(list).child(when(
                    move || count() == 0,
                    move || {
                        text("没有匹配的窗口")
                            .px_4()
                            .py_6()
                            .text_size(scaled_text(15.))
                            .text_color(move || palette().muted)
                    },
                ))),
        )
        .child(
            view()
                .flex_shrink_0()
                .border_t_1()
                .border_color(move || palette().hairline)
                .px_6()
                .py_3p5()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(move || {
                        if error.get().is_empty() {
                            format!("{} 个窗口  ·  ↑ ↓ 选择  ·  Enter 切换", count())
                        } else {
                            error.get()
                        }
                    })
                    .flex_1()
                    .text_color(move || palette().muted)
                    .text_size(scaled_text(13.5)),
                )
                .child(when(
                    move || count() > ROWS.len(),
                    move || {
                        view()
                            .flex_row()
                            .gap_2()
                            .child(labelled_button(
                                "上一页",
                                "overview-prev",
                                "上一页",
                                || false,
                                move || step(-(ROWS.len() as isize)),
                            ))
                            .child(labelled_button(
                                "下一页",
                                "overview-next",
                                "下一页",
                                || false,
                                move || step(ROWS.len() as isize),
                            ))
                    },
                )),
        )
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
                tabbed: true,
                row,
                rows: 2,
                selected: row == 0,
                ..Default::default()
            },
            title: format!("Window {id}"),
            workspace: "Code".into(),
        }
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
            .filter(|&i| starts_group(&rows, i))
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
                window_list(items, cursor, move |i| {
                    cursor.set(i);
                    items.update(|rows| {
                        for (index, item) in rows.iter_mut().enumerate() {
                            item.entry.active = index == i;
                            if item.entry.column == 0 {
                                item.entry.selected = index == i;
                            }
                        }
                    });
                })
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
        app.wait_for_within("已聚焦   ·   已选中   ·   标签 2/2", wait)
            .unwrap();
    }
}
