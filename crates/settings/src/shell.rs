use crate::ui::*;
use ::ui::{motion, scaled_text};
use lattide_control::{Command, send, snapshot};
use lattide_desktop_shell::{focus_label, programs, search};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

pub fn center() -> impl IntoElement {
    load_theme();
    let p = palette();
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
    let mut workspaces = view().flex_row().gap_1().px_4().pb_3();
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
                labelled_button(
                    key,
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
    view()
        .size_full()
        .bg(p.background)
        .child(title_bar("控制中心"))
        .child(
            scroll().flex_1().child(
                view()
                    .p_5()
                    .gap_4()
                    .child(
                        section("工作区").child(workspaces).child(
                            text(move || label.get())
                                .px_4()
                                .pb_3()
                                .text_color(p.muted)
                                .text_size(scaled_text(14.)),
                        ),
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
                            .flex_row()
                            .gap_2()
                            .child(action("窗口概览", Command::Overview))
                            .child(action("应用启动器", Command::Launcher))
                            .child(action("快捷键总览", Command::Shortcuts))
                            .child(action("桌面设置", Command::Settings)),
                    )
                    .child(
                        text(move || error.get())
                            .text_color(p.error)
                            .text_size(scaled_text(13.)),
                    ),
            ),
        )
}

pub(crate) fn fallback_icon(name: &str) -> impl IntoElement {
    let p = palette();
    let letter = name.chars().next().unwrap_or('?').to_string();
    view()
        .size(px(24.))
        .rounded_md()
        .bg(p.inset)
        .items_center()
        .justify_center()
        .child(text(letter).text_color(p.text).text_size(scaled_text(13.)))
}

pub fn launcher() -> impl IntoElement {
    load_theme();
    const PAGE: usize = 8;
    let p = palette();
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
        .h(px(44.))
        .px_3()
        .rounded_md()
        .bg(p.inset)
        .border_1()
        .border_color(p.border)
        .focus(move |s| s.ring(px(2.)).ring_color(p.primary))
        .text_color(p.text)
        .text_size(scaled_text(16.));
    let mut rows = view().gap_1();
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
        let fill = move || if active() { p.primary } else { p.panel };
        rows = rows.child(when(
            move || index() < count(),
            move || {
                nsh_base::button()
                    .accessibility_label(move || Some(name().into()))
                    .rounded_md()
                    .px_3()
                    .h(px(40.))
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .bg(fill)
                    .transition_colors()
                    .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
                    .active(move |s| s.bg(move || p.press(fill())))
                    .hover(move |s| s.bg(move || p.hover(fill())))
                    .focus_visible(move |s| s.ring(px(2.)).ring_color(p.primary))
                    .child(when(
                        move || show_icons,
                        move || {
                            dynamic(move || {
                                let src = hits.with(|ids| {
                                    ids.get(index())
                                        .and_then(|id| icons.with(|cache| cache.get(id).cloned()))
                                });
                                match src {
                                    Some(src) => image(src).size(px(24.)).into_element(),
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
                            .text_color(move || if active() { p.on_primary } else { p.text })
                            .text_size(scaled_text(15.)),
                    )
                    .on_press(move || open(index()))
            },
        ));
    }
    view()
        .size_full()
        .bg(p.background)
        .child(title_bar("应用启动器"))
        .child(
            view()
                .p_4()
                .gap_3()
                .flex_1()
                .min_h_0()
                .child(input)
                .child(scroll().flex_1().min_h_0().child(rows))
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
                                        "{} / {}    ↑ ↓ 选择    Enter 打开",
                                        selected.get() + 1,
                                        count()
                                    )
                                }
                            })
                            .text_color(p.muted)
                            .text_size(scaled_text(13.)),
                        )
                        .child(view().flex_1())
                        .child(button("上一页", || false, move || step(-(PAGE as isize))))
                        .child(button("下一页", || false, move || step(PAGE as isize))),
                )
                .child(
                    text(move || error.get())
                        .text_color(p.error)
                        .text_size(scaled_text(13.)),
                ),
        )
}
