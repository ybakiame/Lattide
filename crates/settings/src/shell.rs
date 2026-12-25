use crate::ui::*;
use ::ui::{icon, motion, scaled_text};
use lattide_control::{Command, send, snapshot};
use lattide_desktop_shell::{focus_label, programs, search};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

pub fn center() -> impl IntoElement {
    load_theme();
    let win = nsh_core::element::desktop::current_window();
    on_key("escape", move |_| win.close());
    let state = signal(snapshot());
    let error = signal(String::new());
    let label = signal(String::new());
    let visible = signal(9usize);
    let refresh = move || {
        let next = snapshot();
        let line = match &next {
            Some(s) if s.warning => "配置无效，正在沿用上次有效设置".into(),
            Some(s) => {
                let c = std::fs::read_to_string(lattide_config::path())
                    .ok()
                    .and_then(|s| lattide_config::Config::parse(&s).ok());
                let mut line = focus_label(s, c.as_ref());
                if let Some(config) = c {
                    let name = &config.workspace_names[s.current];
                    if !name.is_empty() {
                        line = format!("{name}  ·  {line}");
                    }
                    let mut counts = [0; 9];
                    if let Some(layout) = lattide_control::layout() {
                        for row in layout.windows {
                            counts[row.workspace] += 1;
                        }
                        visible.set(config.workspace_count(s.current, &counts));
                    }
                }
                line
            }
            None => "请先启动 Lattide 管理器".into(),
        };
        label.set(line);
        state.set(next);
    };
    refresh();
    set_interval(std::time::Duration::from_millis(500), refresh);
    let run = move |cmd| match send(cmd) {
        Err(e) => error.set(e),
        Ok(()) if cmd == Command::ToggleEffects => error.set(String::new()),
        Ok(()) => nsh_core::element::desktop::current_window().close(),
    };
    let mut workspaces = option_group(palette);
    for (i, key) in ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
        .into_iter()
        .enumerate()
    {
        const IDS: [&str; 9] = [
            "center-ws-one",
            "center-ws-two",
            "center-ws-three",
            "center-ws-four",
            "center-ws-five",
            "center-ws-six",
            "center-ws-seven",
            "center-ws-eight",
            "center-ws-nine",
        ];
        workspaces = workspaces.child(when(
            move || i < visible.get(),
            move || {
                option_button(
                    palette,
                    IDS[i],
                    key,
                    move || state.with(|s| s.as_ref().is_some_and(|s| s.current == i)),
                    move || run(Command::Workspace(i as u8)),
                )
            },
        ));
    }
    let paused = move || state.with(|s| s.as_ref().is_some_and(|s| s.paused));
    let action = move |label, cmd| button(label, || false, move || run(cmd));
    let quick_tile = move |label: &'static str, glyph: &'static str, cmd| {
        nsh_base::button()
            .test_id(label)
            .accessibility_label(move || Some(label.into()))
            .flex_1()
            .min_w_0()
            .h(px(48.))
            .px_4()
            .rounded_xl()
            .border_1()
            .border_color(move || palette().hairline)
            .bg(move || palette().panel)
            .flex_row()
            .items_center()
            .gap_3()
            .transition_colors()
            .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
            .hover(move |s| s.bg(move || palette().hover(palette().panel)))
            .active(move |s| s.bg(move || palette().press(palette().panel)))
            .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
            .child(
                view()
                    .text_color(move || palette().primary)
                    .child(icon::glyph(glyph, 18.)),
            )
            .child(
                text(label)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(scaled_text(15.))
                    .text_color(move || palette().text),
            )
            .on_press(move || run(cmd))
    };
    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("控制中心"))
        .child(
            scroll().flex_1().child(
                view()
                    .p_6()
                    .gap_5()
                    .child(
                        section("工作区")
                            .description(move || label.get())
                            .child(view().px_5().pb_4().flex_row().child(workspaces)),
                    )
                    .child(
                        section("当前会话")
                            .child(
                                setting_row(
                                    palette,
                                    "窗口效果",
                                    view()
                                        .child(when(
                                            move || !paused(),
                                            move || action("暂停效果", Command::ToggleEffects),
                                        ))
                                        .child(when(paused, move || {
                                            action("恢复效果", Command::ToggleEffects)
                                        })),
                                )
                                .help("仅影响本次运行，保留应用规则")
                                .divided(true),
                            )
                            .child(
                                setting_row(
                                    palette,
                                    "滚动平铺",
                                    action("切换列宽", Command::Width),
                                )
                                .divided(true),
                            ),
                    )
                    .child(
                        view()
                            .gap_2p5()
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2p5()
                                    .child(quick_tile(
                                        "窗口概览",
                                        icon::icons::LAYERS,
                                        Command::Overview,
                                    ))
                                    .child(quick_tile(
                                        "应用启动器",
                                        icon::icons::SEARCH,
                                        Command::Launcher,
                                    )),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2p5()
                                    .child(quick_tile(
                                        "快捷键总览",
                                        icon::icons::COMMAND,
                                        Command::Shortcuts,
                                    ))
                                    .child(quick_tile(
                                        "桌面设置",
                                        icon::icons::SLIDERS,
                                        Command::Settings,
                                    )),
                            ),
                    )
                    .child(when(
                        move || !error.get().is_empty(),
                        move || {
                            text(move || error.get())
                                .text_color(move || palette().error)
                                .text_size(scaled_text(13.5))
                        },
                    )),
            ),
        )
}

pub(crate) fn fallback_icon(name: &str) -> impl IntoElement {
    let letter = name.chars().next().unwrap_or('?').to_string();
    view()
        .size(px(26.))
        .rounded_md()
        .bg(move || palette().inset)
        .items_center()
        .justify_center()
        .child(
            text(letter)
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || palette().text)
                .text_size(scaled_text(13.5)),
        )
}

pub fn launcher() -> impl IntoElement {
    load_theme();
    const PAGE: usize = 8;
    let win = nsh_core::element::desktop::current_window();
    on_key("escape", move |_| win.close());
    let entries = signal(programs());
    let hits = signal(entries.with(|v| search(v, "")));
    let selected = signal(0usize);
    let show_icons = std::fs::read_to_string(lattide_config::path())
        .ok()
        .and_then(|s| lattide_config::Config::parse(&s).ok())
        .is_some_and(|c| c.launcher_icons);
    let icons = signal(std::collections::HashMap::<usize, ImageSrc>::new());
    if show_icons {
        let requested = std::cell::RefCell::new(std::collections::HashSet::new());
        effect(move || {
            let start = selected.get() / PAGE * PAGE;
            let pending = hits.with(|ids| {
                ids.iter()
                    .skip(start)
                    .take(PAGE)
                    .copied()
                    .filter(|id| requested.borrow_mut().insert(*id))
                    .map(|id| (id, entries.with(|e| e[id].clone())))
                    .collect::<Vec<_>>()
            });
            if pending.is_empty() {
                return;
            }
            spawn(async move {
                if let Ok(images) = blocking(move || {
                    pending
                        .into_iter()
                        .filter_map(|(id, entry)| entry.icon_rgba().map(|pixels| (id, pixels)))
                        .collect::<Vec<_>>()
                })
                .await
                {
                    icons.update(|cache| {
                        for (id, pixels) in images {
                            cache.insert(id, ImageSrc::rgba(32, 32, pixels));
                        }
                    });
                }
            });
        });
    }
    let error = signal(String::new());
    let count = move || hits.with(Vec::len);
    let open = move |i: usize| {
        if let Some(id) = hits.with(|v| v.get(i).copied()) {
            match entries.with(|v| v[id].open()) {
                Ok(()) => nsh_core::element::desktop::current_window().close(),
                Err(e) => error.set(e),
            }
        }
    };
    let step = move |n: isize| {
        if count() > 0 {
            selected.set(selected.get().saturating_add_signed(n).min(count() - 1));
        }
    };
    on_key("down", move |_| step(1));
    on_key("up", move |_| step(-1));
    let input = nsh_base::input()
        .auto_focus(true)
        .label(|| SharedString::from("搜索应用"))
        .placeholder("搜索开始菜单")
        .on_change(move |s: &str| {
            selected.set(0);
            hits.set(entries.with(|v| search(v, s)));
            error.set(String::new())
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
    let mut rows = view().gap_2();
    for n in 0..PAGE {
        let index = move || selected.get() / PAGE * PAGE + n;
        let name = move || {
            hits.with(|v| {
                v.get(index())
                    .map(|&i| entries.with(|e| e[i].name.clone()))
                    .unwrap_or_default()
            })
        };
        let active = move || selected.get() == index();
        let fill = move || {
            let p = palette();
            if active() { p.primary } else { p.panel }
        };
        rows = rows.child(when(
            move || index() < count(),
            move || {
                nsh_base::button()
                    .accessibility_label(move || Some(name().into()))
                    .selected(active)
                    .rounded_lg()
                    .border_1()
                    .border_color(move || {
                        let p = palette();
                        if active() { p.primary } else { p.hairline }
                    })
                    .px_4()
                    .h(px(46.))
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .bg(fill)
                    .transition_colors()
                    .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
                    .active(move |s| s.bg(move || palette().press(fill())))
                    .hover(move |s| s.bg(move || palette().hover(fill())))
                    .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
                    .child(when(
                        move || show_icons,
                        move || {
                            dynamic(move || {
                                let src = hits.with(|ids| {
                                    ids.get(index())
                                        .and_then(|id| icons.with(|cache| cache.get(id).cloned()))
                                });
                                match src {
                                    Some(src) => image(src).size(px(26.)).into_element(),
                                    None => fallback_icon(&name()).into_element(),
                                }
                            })
                        },
                    ))
                    .child(
                        text(name)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                let p = palette();
                                if active() { p.on_primary } else { p.text }
                            })
                            .text_size(scaled_text(15.5)),
                    )
                    .on_press(move || open(index()))
            },
        ));
    }
    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("应用启动器"))
        .child(
            view()
                .px_6()
                .pt_5()
                .pb_3()
                .gap_4()
                .flex_1()
                .min_h_0()
                .child(input)
                .child(scroll().flex_1().min_h_0().child(rows)),
        )
        .child(
            view()
                .flex_shrink_0()
                .border_t_1()
                .border_color(move || palette().hairline)
                .px_6()
                .py_3p5()
                .gap_2()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                if count() == 0 {
                                    "未找到应用".into()
                                } else {
                                    format!(
                                        "{} / {}  ·  ↑ ↓ 选择  ·  Enter 打开",
                                        selected.get() + 1,
                                        count()
                                    )
                                }
                            })
                            .text_color(move || palette().muted)
                            .text_size(scaled_text(13.5)),
                        )
                        .child(view().flex_1())
                        .child(button("上一页", || false, move || step(-(PAGE as isize))))
                        .child(button("下一页", || false, move || step(PAGE as isize))),
                )
                .child(when(
                    move || !error.get().is_empty(),
                    move || {
                        text(move || error.get())
                            .text_color(move || palette().error)
                            .text_size(scaled_text(13.5))
                    },
                )),
        )
}
