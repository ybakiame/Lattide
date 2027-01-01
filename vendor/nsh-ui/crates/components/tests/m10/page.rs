use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette, arrange,
    button::button,
    chrome,
    data::{Chart, ChartKind},
    form::{self, Choice, FieldNote, SelectItem},
    list, popup,
    scale::{self, Type},
    search,
    setting::NumericField,
    status::{self, BadgeTone},
};

fn menu(
    p: impl Palette,
    id: &'static str,
    reverse: impl Fn() + Copy + 'static,
    selected: Signal<String>,
) -> impl IntoElement {
    popup::Anchor::default()
        .available(Size::new(px(scale::FIELD), px(scale::SLIDER_FIELD)))
        .menu(p)
        .trigger(popup::trigger(p, id, "更多"))
        .child(popup::command(p, "反转会话顺序", reverse).test_id("audio.reverse"))
        .child(
            popup::submenu(p, "audio.route", "切换输出")
                .child(
                    popup::command(p, "内置扬声器", move || selected.set("speaker".into()))
                        .test_id("audio.speakers"),
                )
                .child(popup::command(p, "蓝牙耳机", move || {
                    selected.set("headset".into())
                })),
        )
        .child(
            popup::command(p, "设为所有应用的默认音频输出设备", || {})
                .test_id("audio.default")
                .disabled(true),
        )
}

pub fn options() -> Vec<SelectItem> {
    let mut music = SelectItem::new("a", "浏览器");
    music.keywords.push("music".into());
    let mut talk = SelectItem::new("b", "浏览器");
    talk.keywords.push("talk".into());
    let mut off = SelectItem::new("c", "播放器");
    off.disabled = true;
    vec![music, talk, off]
}

fn audio(p: impl Palette, busy: bool) -> impl IntoElement {
    let active = signal("a".to_string());
    let tracks = signal(vec![
        ("a", "audio.first", "午后电台", signal(48.)),
        ("b", "audio.second", "线上会议", signal(72.)),
    ]);
    let selected = signal("system".to_string());
    let expanded = signal(true);
    let area = element_ref();
    let reverse = move || {
        arrange::animate_reorder(area);
        tracks.update(|v| v.reverse());
    };
    let anchor = popup::Anchor::default();
    let details = anchor
        .popover(p)
        .trigger(popup::trigger(p, "audio.info", "详情"))
        .child(
            view()
                .gap(scale::gap)
                .max_w(px(scale::FIELD))
                .child(Type::Emphasis.apply("播放来源"))
                .child(Type::Supporting.apply("浏览器中的两个标签页正在播放，音量可以分别调节。"))
                .child(
                    Type::Supporting
                        .apply("音量调整在松开滑块后生效。")
                        .text_color(move || p().muted),
                ),
        );
    let sessions = view().element_ref(&area).gap(scale::field_gap).child(each(
        move || tracks.get(),
        |t| t.0,
        move |item, _| {
            let (key, id, track, value) = item.get_untracked();
            list::list_surface(p, scale::container_radius)
                .p(scale::field_gap)
                .gap(scale::gap)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(scale::gap)
                        .child(Type::Emphasis.apply("浏览器"))
                        .child(
                            Type::Supporting
                                .apply(track)
                                .flex_1()
                                .text_color(move || p().muted),
                        )
                        .child(when(
                            move || active.get() == key,
                            move || {
                                status::badge("当前", BadgeTone::Info, p, scale::overlay_radius)
                            },
                        )),
                )
                .child(
                    NumericField::new(id, format!("{track} 音量"), (0., 100., 1.), "%")
                        .render_committed(p, move || value.get(), |_| {}, move |v| value.set(v)),
                )
        },
    ));
    view()
        .gap(scale::field_gap)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(scale::gap)
                .child(Type::Section.apply("播放会话").flex_1())
                .child(details)
                .child(menu(p, "audio.more", reverse, selected)),
        )
        .child(
            Choice::new("audio.source", "播放会话")
                .placeholder("选择播放会话")
                .full_width()
                .filterable("没有匹配的会话")
                .loading(move || busy, "正在读取会话…")
                .description(|key| {
                    match key {
                        "a" => "午后电台",
                        "b" => "线上会议",
                        _ => "设备已断开",
                    }
                    .into()
                })
                .render(
                    p,
                    move || if busy { vec![] } else { options() },
                    move || active.get(),
                    move |key| active.set(key.into()),
                ),
        )
        .child(sessions)
        .child(form::disclosure(
            p,
            "audio.advanced",
            "输出设备",
            move || {
                FieldNote::Help(
                    match selected.get().as_str() {
                        "speaker" => "内置扬声器",
                        "headset" => "蓝牙耳机",
                        _ => "应用跟随系统设置",
                    }
                    .into(),
                )
            },
            expanded,
            move || {
                Choice::new("audio.output", "输出设备")
                    .full_width()
                    .render(
                        p,
                        || {
                            vec![
                                SelectItem::new("system", "系统默认"),
                                SelectItem::new("speaker", "内置扬声器"),
                                SelectItem::new("headset", "蓝牙耳机"),
                            ]
                        },
                        move || selected.get(),
                        move |v| selected.set(v.into()),
                    )
                    .into_element()
            },
        ))
}

fn metrics(p: impl Palette) -> impl IntoElement {
    let mut panel = view().gap(scale::gap);
    for (kind, id, title, reading, tone, series) in [
        (
            ChartKind::Line,
            "load",
            "处理器",
            "48% · 采样中断 5 秒",
            BadgeTone::Info,
            vec![
                15, 24, 27, 15, 32, 47, 65, 51, 38, -1, 38, 61, 84, 54, 49, 64, 50, 45, 54, 48,
            ],
        ),
        (
            ChartKind::Bars,
            "network",
            "网络接收",
            "6.4 MB/s",
            BadgeTone::Success,
            vec![
                9, 15, 32, 28, 13, 43, 60, 42, 29, 51, 32, 20, 24, 12, 27, 32, 41, 43, 58, 64,
            ],
        ),
        (
            ChartKind::Sparkline,
            "disk",
            "磁盘活动",
            "28%",
            BadgeTone::Info,
            vec![
                14, 6, 56, 63, 32, 24, 20, 14, 8, 9, 6, 10, 24, 35, 72, 41, 15, 19, 23, 28,
            ],
        ),
        (
            ChartKind::Ring,
            "memory",
            "内存占用",
            "76% · 12.2 / 16 GB",
            BadgeTone::Warning,
            vec![76],
        ),
    ] {
        panel = panel.child(
            list::list_surface(p, scale::container_radius)
                .px(scale::field_gap)
                .py(scale::gap)
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .items_center()
                        .child(Type::Emphasis.apply(title).flex_1())
                        .child(Type::Data.apply(reading)),
                )
                .child(
                    Chart::new(kind)
                        .tone(tone)
                        .range(0., 100.)
                        .render(
                            p,
                            move || {
                                series
                                    .iter()
                                    .map(|n| (*n >= 0).then_some(*n as f64))
                                    .collect()
                            },
                            format!("{title} {reading}"),
                        )
                        .test_id(id),
                ),
        );
    }
    panel
}

fn processes(p: impl Palette) -> impl IntoElement {
    let rows = signal((1..=1000u32).collect::<Vec<_>>());
    let selected = signal(None);
    let query = signal(String::new());
    let list = list::VirtualRows::new(
        move |i| rows.with(|v| v.get(i).copied()),
        move |key| rows.with(|v| v.iter().position(|k| k == key)),
    );
    let saved = signal(None);
    let handle = list.clone();
    let submit = move |q: &str| {
        if query.get().is_empty() {
            saved.set(handle.anchor());
        }
        query.set(q.into());
        rows.set(
            (1..=1000u32)
                .filter(|n| n.to_string().contains(q))
                .collect(),
        );
        if q.is_empty()
            && let Some(k) = saved.get()
        {
            let handle = handle.clone();
            after_answer(move || {
                handle.scroll_to(&k);
            });
        }
    };
    let jump = list.clone();
    view()
        .flex_1()
        .min_h_0()
        .gap(scale::gap)
        .child(search::field(
            p,
            ("process.search", "按进程编号搜索"),
            move || query.get(),
            || false,
            |_| {},
            submit,
            || {},
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    Type::Supporting
                        .apply(move || format!("{} 个进程", rows.with(Vec::len)))
                        .flex_1()
                        .text_color(move || p().muted),
                )
                .child(
                    button(p, "定位当前应用")
                        .test_id("process.jump")
                        .disabled(move || !rows.with(|ids| ids.contains(&800)))
                        .on_press(move || {
                            jump.scroll_to(&800);
                        }),
                ),
        )
        .child(
            list::list_surface(p, scale::container_radius)
                .flex_1()
                .min_h_0()
                .child(
                    list.render(
                        move || rows.with(Vec::len),
                        |_| {},
                        move |key| {
                            let title =
                                ["浏览器", "音乐播放器", "窗口管理器", "文件管理器", "终端"]
                                    [key as usize % 5];
                            list::list_row(p)
                                .selected(move || selected.get() == Some(key))
                                .spoken(move || format!("{title} · PID {key}").into())
                                .on_press(move || selected.set(Some(key)))
                                .child(Type::Body.apply(title).flex_1())
                                .trailing(
                                    Type::Data
                                        .apply(format!("PID {key}"))
                                        .text_color(move || p().muted),
                                )
                        },
                    )
                    .flex_1()
                    .test_id("process.list")
                    .empty(Type::Supporting.apply("没有匹配的进程").p(scale::field_gap)),
                ),
        )
}

pub fn panel(p: impl Palette, initial: usize, busy: bool) -> impl IntoElement {
    let tab = signal(initial);
    let mut tabs = chrome::segmented_bar(|| "控制中心".into(), p, scale::radius);
    for (i, id, title) in [
        (0, "tab.audio", "听见"),
        (1, "tab.system", "系统"),
        (2, "tab.process", "进程"),
    ] {
        tabs = tabs.child(
            chrome::segmented_tab(
                move || title.into(),
                move || tab.get() == i,
                move || tab.set(i),
                p,
                scale::radius,
            )
            .test_id(id),
        );
    }
    let mut column = chrome::page_column()
        .flex_1()
        .min_h_0()
        .py(scale::page_inset)
        .gap(scale::field_gap)
        .child(chrome::page_title(p, "控制中心"))
        .child(tabs);
    // Keep the values and the scroll position of these three fixed tabs.
    for index in 0..3 {
        let active = move || tab.get() == index;
        let visited = signal(false);
        effect(move || {
            if active() {
                visited.set(true)
            }
        });
        column = column.child(when(
            move || visited.get(),
            move || {
                view()
                    .flex_1()
                    .min_h_0()
                    .style_when(move || !active(), |s| s.hidden())
                    .accessibility_elements_hidden(move || !active())
                    .child(match index {
                        2 => processes(p).into_element(),
                        1 => scroll().flex_1().min_h_0().child(metrics(p)).into_element(),
                        _ => scroll()
                            .flex_1()
                            .min_h_0()
                            .child(audio(p, busy))
                            .into_element(),
                    })
            },
        ));
    }
    chrome::page_frame(p).child(column)
}

/// Window-local edge placement and focus checks, using four independent owners.
pub fn corners(p: impl Palette) -> impl IntoElement {
    let last = signal(String::new());
    let edge = move |id: &'static str| {
        popup::Anchor::default()
            .available(Size::new(px(scale::FIELD), px(scale::SLIDER_FIELD)))
            .menu(p)
            .trigger(popup::trigger(p, id, "更多"))
            .on_open_change(move |e: &popup::MenuEvent| {
                if let popup::MenuEvent::OpenChange(false, reason) = e {
                    last.set(format!("{id} {reason:?}"));
                }
            })
            .child(popup::command(p, "切换音频输出设备", || {}).test_id("route"))
            .child(
                popup::command(p, "此应用当前未在播放", || {})
                    .test_id("offline")
                    .disabled(true),
            )
    };
    let row = move |left, right| {
        view()
            .w_full()
            .flex_row()
            .justify_between()
            .child(edge(left))
            .child(edge(right))
    };
    chrome::page_frame(p)
        .justify_between()
        .p(scale::gap)
        .child(row("top.left", "top.right"))
        .child(
            view()
                .test_id("help")
                .role(AccessibilityRole::Button)
                .on_press(move || last.set("details".into()))
                .tooltip(
                    popup::Anchor::default()
                        .tooltip(p, "显示当前播放来源")
                        .delay(0.),
                )
                .child(Type::Body.apply("会话详情")),
        )
        .child(Type::Supporting.apply(move || last.get()))
        .child(row("bottom.left", "bottom.right"))
}
