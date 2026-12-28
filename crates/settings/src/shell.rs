use crate::ui::*;
use ::ui::{button::surface_button, icon, input::input as ui_input, scaled_text, search as panel};
use lattide_control::{Command, Outcome, Receipt, send, snapshot};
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
    let pending = stored(None::<(Command, Receipt)>);
    let run = move |cmd| {
        if pending.with(|v| v.is_some()) {
            return;
        }
        match send(cmd) {
            Err(e) => error.set(e),
            Ok(receipt) => {
                error.set(String::new());
                pending.replace(Some((cmd, receipt)));
            }
        }
    };
    let panel = nsh_core::element::desktop::current_window();
    set_interval(std::time::Duration::from_millis(50), move || {
        let Some((cmd, result)) = pending.with(|v| v.as_ref().map(|(cmd, r)| (*cmd, r.poll())))
        else {
            return;
        };
        if matches!(result, Ok(None)) {
            return;
        }
        pending.replace(None);
        match result {
            Err(e) => error.set(e),
            Ok(Some(Outcome::Rejected)) => error.set("管理器未能执行此操作".into()),
            _ if cmd == Command::ToggleEffects => refresh(),
            _ => panel.close(),
        }
    });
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
    let action = move |id, label, cmd| named_button(label, id, || false, move || run(cmd));
    let quick_tile = move |id: &'static str, label: &'static str, glyph: &'static str, cmd| {
        surface_button(palette)
            .test_id(id)
            .spoken(move || label.into())
            .flex_1()
            .height(48.)
            .radius(12.)
            .padding(16., 0.)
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
                    .p_5()
                    .gap_4()
                    .child(
                        section("工作区")
                            .description(move || label.get())
                            .child(view().px_5().pb_4().flex_row().child(workspaces)),
                    )
                    .child(section("音量").child(crate::popup::volume::controls(false)))
                    .child(
                        section("当前会话")
                            .child(
                                setting_row(
                                    palette,
                                    "窗口效果",
                                    view()
                                        .child(when(
                                            move || !paused(),
                                            move || {
                                                action(
                                                    "center-pause",
                                                    "暂停效果",
                                                    Command::ToggleEffects,
                                                )
                                            },
                                        ))
                                        .child(when(paused, move || {
                                            action(
                                                "center-resume",
                                                "恢复效果",
                                                Command::ToggleEffects,
                                            )
                                        })),
                                )
                                .help("仅影响本次运行，保留应用规则")
                                .divided(true),
                            )
                            .child(
                                setting_row(
                                    palette,
                                    "滚动平铺",
                                    action("center-width", "切换列宽", Command::Width),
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
                                        "center-overview",
                                        "窗口概览",
                                        icon::icons::LAYERS,
                                        Command::Overview,
                                    ))
                                    .child(quick_tile(
                                        "center-launcher",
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
                                        "center-shortcuts",
                                        "快捷键总览",
                                        icon::icons::COMMAND,
                                        Command::Shortcuts,
                                    ))
                                    .child(quick_tile(
                                        "center-settings",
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
    const ROWS: [&str; 8] = [
        "app-first",
        "app-second",
        "app-third",
        "app-fourth",
        "app-fifth",
        "app-sixth",
        "app-seventh",
        "app-eighth",
    ];
    const PAGE: usize = ROWS.len();
    let win = nsh_core::element::desktop::current_window();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| win.close(),
    );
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
    let pages = page_controls(selected, count, || PAGE, ["launcher-prev", "launcher-next"]);
    let input = ui_input(palette, "搜索应用")
        .auto_correct(false)
        .test_id("launcher-query")
        .auto_focus(true)
        .placeholder("搜索开始菜单")
        .large()
        .on_change(move |s: &str| {
            selected.set(0);
            hits.set(entries.with(|v| search(v, s)));
            error.set(String::new())
        })
        .on_submit(move |_: &str| open(selected.get()));
    let mut rows = view().gap_2();
    for (n, id) in ROWS.into_iter().enumerate() {
        let index = move || selected.get() / PAGE * PAGE + n;
        let name = move || {
            hits.with(|v| {
                v.get(index())
                    .map(|&i| entries.with(|e| e[i].name.clone()))
                    .unwrap_or_default()
            })
        };
        let active = move || selected.get() == index();
        rows = rows.child(when(
            move || index() < count(),
            move || {
                let leading = show_icons.then(|| {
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
                    .into_element()
                });
                panel::result_row(palette, name, active, || false, leading)
                    .test_id(id)
                    .spoken(move || name().into())
                    .on_press(move || open(index()))
            },
        ));
    }
    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("应用启动器"))
        .child(panel::body(input, None, rows))
        .child(
            panel::footer(
                palette,
                move || {
                    if count() == 0 {
                        "未找到应用".into()
                    } else {
                        format!(
                            "{} / {}  ·  ↑ ↓ 选择  ·  Enter 打开",
                            selected.get() + 1,
                            count()
                        )
                    }
                },
                pages,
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
