use crate::ui::*;
use ::ui::{button::surface_button, icon, input::input as ui_input, scaled_text, search as panel};
use lattide_control::{Command, Outcome, Receipt, send, snapshot};
use lattide_desktop_shell::{focus_label, programs, search};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Column {
    Tile(u8),
    Floating,
    Missing,
}

impl Column {
    fn current(layout: &lattide_control::Layout, workspace: usize) -> Self {
        match layout
            .windows
            .iter()
            .find(|row| row.active && row.workspace == workspace && !row.minimized)
        {
            Some(row) if row.floating => Self::Floating,
            Some(row) => Self::Tile(row.width),
            None => Self::Missing,
        }
    }

    fn help(self) -> String {
        match self {
            Self::Tile(width) => format!("当前 {width}% · 仅调整当前聚焦窗口所在列"),
            Self::Floating => "当前窗口为浮动窗口，无法调整列宽".into(),
            Self::Missing => "请先聚焦一个平铺窗口".into(),
        }
    }
}

fn width_controls(
    presets: Signal<Vec<u8>>,
    column: Signal<Column>,
    run: impl Fn(Command) + Copy + 'static,
) -> impl IntoElement {
    let options = each(
        move || presets.get().into_iter().enumerate().collect::<Vec<_>>(),
        |slot| *slot,
        move |slot, _| {
            let (i, width) = slot.get();
            ::ui::button::button(palette, format!("{width}%"))
                .test_id(format!("center-width-{i}"))
                .spoken(format!("列宽 {width}%"))
                .selected(move || column.get() == Column::Tile(width))
                .disabled(move || !matches!(column.get(), Column::Tile(_)))
                .on_press(move || run(Command::SetWidth(width)))
        },
    );
    view()
        .border_t_1()
        .border_color(move || palette().hairline)
        .px_5()
        .py_3()
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text("平铺列宽")
                        .text_size(scaled_text(15.))
                        .text_color(move || palette().text),
                )
                .child(
                    view().flex_1().min_w_0().child(
                        text(move || column.get().help())
                            .test_id("center-width-status")
                            .tabular_nums()
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().muted),
                    ),
                ),
        )
        .child(view().flex_row().flex_wrap().gap_2().child(options))
}

pub fn center() -> impl IntoElement {
    let config = stored(None);
    let presets = signal(Vec::<u8>::new());
    watch_config(move |c| {
        presets.set(c.width_presets.clone());
        config.replace(Some(c.clone()));
    });
    let win = nsh_core::element::desktop::current_window();
    on_key("escape", move |_| win.close());
    let state = signal(snapshot());
    let error = signal(String::new());
    let label = signal(String::new());
    let visible = signal(9usize);
    let workspace = signal(String::new());
    let column = signal(Column::Missing);
    let refresh = move || {
        let next = snapshot();
        let mut active = Column::Missing;
        let mut detail = "请先启动 Lattide 管理器".to_owned();
        let mut line = String::new();
        if let Some(s) = &next {
            let mut counts = [0; 9];
            let count = lattide_control::layout()
                .filter(|layout| layout.current == s.current)
                .map(|layout| {
                    counts = layout.counts();
                    active = Column::current(&layout, s.current);
                    format!(" · {} 个窗口", counts[s.current])
                })
                .unwrap_or_default();
            let name = config.with(|cfg| {
                line = focus_label(s, cfg.as_ref());
                cfg.as_ref()
                    .map(|c| {
                        visible.set(c.workspace_count(s.current, &counts));
                        c.workspace_names[s.current].trim()
                    })
                    .filter(|n| !n.is_empty())
                    .map(|n| format!(" · {n}"))
                    .unwrap_or_default()
            });
            detail = format!(
                "当前位于工作区 {}{name}{count} · 点击编号切换 Lattide 工作区",
                s.current + 1
            );
            if s.warning {
                detail.push_str("。配置无效，沿用上次设置");
            }
        }
        column.set(active);
        workspace.set(detail);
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
            _ if matches!(cmd, Command::ToggleEffects | Command::SetWidth(_)) => refresh(),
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
                option_button_named(
                    palette,
                    IDS[i],
                    key,
                    format!("切换到工作区 {key}"),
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
                    .px_5()
                    .py_4()
                    .gap_3()
                    .child(
                        section("工作区")
                            .description(move || workspace.get())
                            .child(view().px_5().pb_4().flex_row().child(workspaces)),
                    )
                    .child(
                        section("系统音量")
                            .description("系统默认输出设备")
                            .child(crate::popup::volume::controls(false)),
                    )
                    .child(
                        section("当前窗口")
                            .description(move || label.get())
                            .child(width_controls(presets, column, run)),
                    )
                    .child(
                        section("全部工作区").child(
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
                                        action("center-resume", "恢复效果", Command::ToggleEffects)
                                    })),
                            )
                            .help("对全部工作区生效 · 仅限本次运行，保留应用规则")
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

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_control::{Entry, Layout};

    #[test]
    fn width_tracks_only_the_current_active_tile() {
        let mut layout = Layout {
            current: 1,
            windows: vec![
                Entry {
                    active: true,
                    width: 33,
                    ..Default::default()
                },
                Entry {
                    workspace: 1,
                    width: 50,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(Column::current(&layout, 1), Column::Missing);
        layout.windows[1].active = true;
        assert_eq!(Column::current(&layout, 1), Column::Tile(50));
        layout.windows[1].floating = true;
        assert_eq!(Column::current(&layout, 1), Column::Floating);
        layout.windows[1].minimized = true;
        assert_eq!(Column::current(&layout, 1), Column::Missing);
    }

    #[component]
    fn WidthHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("widths")
            .content(|| {
                let column = signal(Column::Tile(42));
                let presets = signal(vec![67, 42, 100, 25, 35, 45, 55, 65, 75]);
                view()
                    .child(width_controls(presets, column, move |cmd| {
                        let Command::SetWidth(w) = cmd else {
                            panic!("expected direct width")
                        };
                        column.set(Column::Tile(w));
                    }))
                    .child(named_button(
                        "更换档位",
                        "change",
                        || false,
                        move || presets.set(vec![33, 50, 67]),
                    ))
                    .child(named_button(
                        "浮动",
                        "float",
                        || false,
                        move || column.set(Column::Floating),
                    ))
                    .child(named_button(
                        "清空",
                        "clear",
                        || false,
                        move || column.set(Column::Missing),
                    ))
            })
            .into_element()
    }

    #[test]
    fn center_width_wraps_and_reflects_layout() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<WidthHarness>());
        cfg.viewport = Size::new(px(380.), px(650.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let first = "id:center-width-0";
        let second = "id:center-width-1";
        app.wait_for("id:center-width-1 >> text:42%").unwrap();
        let bounds = |s| app.screen().layout(s).unwrap().unwrap().bounds;
        assert!(bounds("id:center-width-8").origin.y > bounds(first).origin.y);
        assert!(app.screen().selected(second).unwrap());
        app.press(first).unwrap();
        assert!(app.screen().selected(first).unwrap());
        assert!(!app.screen().selected(second).unwrap());
        app.press("id:change").unwrap();
        app.wait_for("id:center-width-2 >> text:67%").unwrap();
        assert!(app.screen().selected("id:center-width-2").unwrap());
        assert_eq!(app.screen().count("id:center-width-3").unwrap(), 0);
        for id in ["id:float", "id:clear"] {
            app.press(id).unwrap();
            assert!(!app.screen().enabled(first).unwrap());
            assert!(!app.screen().selected(first).unwrap());
        }
    }
}
