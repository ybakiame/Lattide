#[path = "m10/page.rs"]
mod page;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{
    default_palette, form::Choice, list::VirtualRows, search, setting::NumericField,
};
use std::time::Duration;

fn start(root: Root) -> Result<Headless, String> {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(760.), px(740.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    Ok(app)
}

#[component]
fn Center() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("center")
        .content(move || page::panel(move || palette, 0, false))
}

#[test]
fn center_switches_sections() -> Result<(), String> {
    let mut app = start(Root::of::<Center>())?;
    app.wait_for("id:audio.first")?;
    app.press("id:audio.source")?;
    app.press_keys(&["down", "enter"])?;
    app.press("id:tab.system")?;
    app.wait_for("id:load")?;
    let chart = app.screen().accessibility(Some("id:load"))?.unwrap();
    assert_eq!(chart.name, "处理器 48% · 采样中断 5 秒");
    assert!(
        app.screen()
            .matches("role:image[处理器 48% · 采样中断 5 秒]")?
    );
    app.press("id:tab.process")?;
    app.wait_for("id:process.list")?;
    app.press("id:process.jump")?;
    app.wait_for("PID 800")?;
    app.type_text("id:process.search", "999")?;
    app.press_key("enter")?;
    app.wait_for("PID 999")?;
    app.press_key("ctrl+a")?;
    app.press_key("backspace")?;
    assert_eq!(app.screen().input_text("id:process.search")?, Some(""));
    app.press_key("enter")?;
    app.wait_for("PID 800")?;
    app.press("id:tab.audio")?;
    assert_eq!(
        app.screen().input_text("id:audio.source")?,
        Some("浏览器 · 线上会议")
    );
    Ok(())
}

fn shortcut(key: &'static str, run: impl Fn() + 'static) {
    on_key_with(
        key,
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            for_focus: true,
            over_focused: nsh_core::keymap::OverFocused::Always,
            ..Default::default()
        },
        move |_| run(),
    );
}

#[component]
fn Controlled() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("controlled")
        .content(move || {
            let p = move || palette;
            let volume = signal(50.);
            let disabled = signal(false);
            let epoch = signal(0u64);
            let order = signal(vec![true, false]);
            let writes = signal(Vec::<String>::new());
            let discarded = signal(0);
            let text_value = signal(String::new());
            let cancel = move || discarded.update(|n| *n += 1);
            let chosen = signal("a".to_owned());
            shortcut("f6", move || {
                volume.set(12.);
                order.update(|ids| ids.reverse());
                text_value.set("external".into());
                chosen.set("b".into());
            });
            shortcut("f7", move || epoch.update(|n| *n += 1));
            shortcut("f8", move || disabled.update(|b| *b = !*b));
            shortcut("f9", move || order.set(vec![false]));
            view()
                .size_full()
                .gap_3()
                .child(each(
                    move || order.get(),
                    |v| *v,
                    move |key, _| {
                        let first = key.get_untracked();
                        NumericField::new(
                            if first { "first" } else { "second" },
                            if first {
                                "浏览器 · 电台"
                            } else {
                                "浏览器 · 会议"
                            },
                            (0., 100., 1.),
                            "%",
                        )
                        .disabled(move || disabled.get())
                        .reset_on(move || epoch.get())
                        .on_cancel(cancel)
                        .render_committed(
                            p,
                            move || if first { volume.get() } else { 30. },
                            |_| {},
                            move |v| {
                                writes.update(|w| w.push(format!("{first}={v}")));
                                if first {
                                    volume.set(v);
                                }
                            },
                        )
                    },
                ))
                .child(search::field(
                    p,
                    ("query", "查询"),
                    move || text_value.get(),
                    move || disabled.get(),
                    |_| {},
                    move |q| {
                        writes.update(|w| w.push(q.to_owned()));
                        text_value.set(q.to_owned());
                    },
                    cancel,
                ))
                .child(
                    Choice::new("pick", "会话")
                        .filterable("没有匹配")
                        .placeholder("请选择")
                        .render(
                            p,
                            move || {
                                let mut opts = page::options();
                                if !order.with(|v| v.contains(&true)) {
                                    opts.remove(1);
                                }
                                if order.with(|v| v.first() == Some(&false)) {
                                    opts.reverse();
                                }
                                opts
                            },
                            move || chosen.get(),
                            move |key| {
                                writes.update(|w| w.push(key.into()));
                                chosen.set(key.to_owned());
                            },
                        ),
                )
                .child(text(move || format!("writes {:?}", writes.get())))
                .child(text(move || format!("cancel {}", discarded.get())))
        })
}
fn description(app: &Headless, id: &str) -> String {
    app.screen().accessibility_description(id).unwrap().unwrap()
}
fn drag(app: &mut Headless) -> Result<(), String> {
    app.drag_and_hold(
        "role:adjustable[浏览器 · 电台]",
        Point::new(px(82.), px(0.)),
        Default::default(),
    )
}
#[test]
fn drag_keeps_its_key_and_ignores_feedback_until_release() -> Result<(), String> {
    let mut app = start(Root::of::<Controlled>())?;
    drag(&mut app)?;
    let edited = description(&app, "id:first");
    assert_ne!(edited, "50%");
    app.press_key("f6")?;
    assert_eq!(description(&app, "id:first"), edited);
    assert!(app.screen().shows("writes []"));
    app.drop_held()?;
    let n = edited.trim_end_matches('%');
    assert!(
        app.screen().shows(&format!("writes [\"true={n}\"]")),
        "{:?}",
        app.screen().texts()
    );
    assert_eq!(description(&app, "id:second"), "30%");
    Ok(())
}
#[test]
fn cancelled_gestures_never_resume() -> Result<(), String> {
    for key in ["escape", "f7", "f8", "f9"] {
        let mut app = start(Root::of::<Controlled>())?;
        drag(&mut app)?;
        app.press_key("f6")?;
        app.press_key(key)?;
        if key == "f8" {
            app.press_key("f8")?;
        }
        app.drop_held()?;
        assert!(
            app.screen().shows("writes []"),
            "{key} {:?}",
            app.screen().texts()
        );
        if key != "f9" {
            assert_eq!(description(&app, "id:first"), "12%");
            assert!(app.screen().shows("cancel 1"));
        }
    }
    Ok(())
}

#[test]
fn keyboard_repeat_is_one_gesture() -> Result<(), String> {
    let mut app = start(Root::of::<Controlled>())?;
    app.press_key("tab")?;
    app.hold_key("right", 3)?;
    let n = description(&app, "id:first");
    assert_ne!(n, "50%", "{:?}", app.screen().texts());
    assert!(
        app.screen()
            .shows(&format!("writes [\"true={}\"]", n.trim_end_matches('%'))),
        "{:?}",
        app.screen().texts()
    );
    Ok(())
}

#[test]
fn search_preserves_edits_and_cancels_to_latest_external_text() -> Result<(), String> {
    let mut app = start(Root::of::<Controlled>())?;
    let q = "id:query";
    app.type_text(q, "draft")?;
    app.press_key("f6")?;
    assert_eq!(app.screen().input_text(q)?, Some("draft"));
    app.press_key("escape")?;
    assert_eq!(app.screen().input_text(q)?, Some("external"));
    assert!(app.screen().shows("cancel 1"));
    app.press_key("ctrl+a")?;
    app.type_text(q, "saved")?;
    app.press_keys(&["enter", "enter"])?;
    assert!(
        app.screen().shows("writes [\"saved\"]"),
        "{:?}",
        app.screen().texts()
    );
    Ok(())
}

#[test]
fn combobox_filters_keywords_and_never_commits_external_selection() -> Result<(), String> {
    let mut app = start(Root::of::<Controlled>())?;
    let q = "id:pick";
    app.press(q)?;
    app.compose(q, "浏")?;
    assert!(app.screen().shows("writes []"));
    app.compose(q, "")?;
    app.press_key("ctrl+a")?;
    app.type_text(q, "talk")?;
    app.press_key("enter")?;
    assert!(
        app.screen().shows("writes [\"b\"]"),
        "{:?}",
        app.screen().texts()
    );
    app.press_key("f6")?;
    app.press_key("f9")?;
    assert_eq!(app.screen().input_text(q)?, Some(""));
    assert!(app.screen().shows("writes [\"b\"]"));
    Ok(())
}

#[test]
fn menu_escapes_one_level_at_a_time() -> Result<(), String> {
    let mut app = start(Root::of::<Center>())?;
    app.press("id:audio.more")?;
    app.wait_for("id:audio.route")?;
    app.hover("id:audio.route")?;
    app.wait_for("id:audio.speakers")?;
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:audio.speakers")?);
    assert!(app.screen().matches("id:audio.route")?);
    app.press_key("escape")?;
    assert!(!app.screen().matches("id:audio.route")?);
    Ok(())
}

#[component]
fn Thousand() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("records")
        .content(move || {
            let p = move || palette;
            let rows = signal((1..=1000).collect::<Vec<u32>>());
            let selected = signal(0);
            let range = signal(String::new());
            let mounted = signal(0);
            let saved = signal(None);
            let list = VirtualRows::new(
                move |i| rows.with(|v| v.get(i).copied()),
                move |key| rows.with(|v| v.iter().position(|k| k == key)),
            );
            let jump = list.clone();
            shortcut("f4", move || {
                assert!(jump.scroll_to(&800));
            });
            let save = list.clone();
            shortcut("f5", move || {
                let save = save.clone();
                spawn(async move {
                    let anchor = save.measure_anchor().await.unwrap();
                    saved.set(Some(anchor));
                    rows.set(vec![10, 11, 12]);
                });
            });
            let restore = list.clone();
            shortcut("f6", move || {
                rows.set((0..=1000).collect());
                let restore = restore.clone();
                after_answer(move || assert!(restore.restore(&saved.get().unwrap())));
            });
            shortcut("f7", move || rows.update(|v| v.reverse()));
            shortcut("f8", move || {
                rows.update(|v| v.retain(|key| *key != selected.get()))
            });
            shortcut("f9", move || rows.update(|v| v.insert(0, 0)));
            let first = list.clone();
            view()
                .size_full()
                .child(text(move || format!("selected {}", selected.get())))
                .child(text(move || format!("range {}", range.get())))
                .child(text(move || format!("first {:?}", first.anchor())))
                .child(text(move || format!("mounted {}", mounted.get())))
                .child(
                    list.render(
                        move || rows.with(Vec::len),
                        move |indices| range.set(format!("{indices:?}")),
                        move |id| {
                            mounted.update(|n| *n += 1);
                            cleanup(move || mounted.update(|n| *n -= 1));
                            let clicks = signal(0);
                            nsh_ui_components::list::list_row(p)
                                .spoken(move || format!("PID {id}").into())
                                .on_press(move || {
                                    selected.set(id);
                                    clicks.update(|n| *n += 1);
                                })
                                .child(text(move || format!("row {id} x{}", clicks.get())))
                        },
                    )
                    .test_id("records")
                    .flex_1(),
                )
        })
}
fn mounts(app: &Headless) -> usize {
    let n = app
        .screen()
        .texts()
        .into_iter()
        .find_map(|s| s.strip_prefix("mounted "))
        .unwrap()
        .parse()
        .unwrap();
    assert!(n > 0 && n < 100, "{n}");
    n
}

#[test]
fn thousand_rows_reuse_cells_without_transferring_state() -> Result<(), String> {
    let mut app = start(Root::of::<Thousand>())?;
    app.wait_for("role:button[PID 1]")?;
    let start = mounts(&app);
    app.press("role:button[PID 1]")?;
    app.press_key("f9")?;
    app.press_key("f4")?;
    app.wait_for("role:button[PID 800]")?;
    let jump = mounts(&app);
    assert!(app.screen().shows("row 800 x0"));
    app.scroll("id:records", px(87.))?;
    app.wait(Duration::from_millis(100))?;
    let first = app
        .screen()
        .texts()
        .into_iter()
        .find(|s| s.starts_with("first Some("))
        .unwrap()
        .to_owned();
    eprintln!(
        "visible {:?}, mounted initial={start}, jump={jump}",
        &app.screen().texts()[..4]
    );
    app.press_key("f5")?;
    app.wait_for("role:button[PID 11]")?;
    app.press_key("f6")?;
    app.wait_for(&first)?;
    app.press_key("f7")?;
    app.press_key("f4")?;
    app.wait_for("role:button[PID 800]")?;
    app.press("role:button[PID 800]")?;
    assert!(app.screen().shows("selected 800"));
    app.press_key("f8")?;
    app.wait_for_gone("role:button[PID 800]", Duration::from_millis(500))?;
    app.press_key("enter")?;
    assert!(app.screen().shows("selected 800"));
    mounts(&app);
    Ok(())
}

#[component]
fn Corners() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("corners")
        .content(move || {
            global::<nsh_ui_components::TextScale>().set(nsh_ui_components::TextScale(1.25));
            page::corners(move || palette)
        })
}

#[test]
fn corner_menus_clamp_and_report_their_own_dismissal() -> Result<(), String> {
    let mut app = start(Root::of::<Corners>())?;
    app.set_viewport(Size::new(px(390.), px(360.)))?;
    for id in ["top.left", "top.right", "bottom.right", "bottom.left"] {
        app.press(&format!("id:{id}"))?;
        app.wait_for("id:route")?;
        for item in ["id:route", "id:offline"] {
            let b = app.screen().layout(item)?.unwrap().bounds;
            assert!(
                b.origin.x.0 >= 0.
                    && b.origin.y.0 >= 0.
                    && (b.origin.x + b.size.width).0 <= 390.
                    && (b.origin.y + b.size.height).0 <= 360.,
                "{id} {b:?}"
            );
        }
        assert!(!app.screen().enabled("id:offline")?);
        app.press_key("escape")?;
        app.wait_for(&format!("{id} Cancel"))?;
    }
    let mut app = start(Root::of::<Corners>())?;
    app.press_keys(&["tab", "enter"])?;
    app.wait_for("id:route")?;
    app.press_keys(&["escape", "enter"])?;
    app.wait_for("id:route")?;
    app.press("id:route")?;
    app.wait_for("top.left Select")
}

#[test]
fn tooltip_leaves_the_keyboard_on_its_trigger() -> Result<(), String> {
    let mut app = start(Root::of::<Corners>())?;
    app.press_keys(&["tab", "tab", "tab"])?;
    app.wait_for("显示当前播放来源")?;
    app.press_key("enter")?;
    app.wait_for("details")
}

#[test]
fn rapid_disclosure_reversal_releases_hidden_content() -> Result<(), String> {
    for reduced in [true, false] {
        let mut cfg = EngineConfig::new(Root::of::<Center>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.reduce_motion = reduced;
        cfg.viewport = Size::new(px(760.), px(740.));
        let mut app = Headless::start(cfg).unwrap();
        app.first_render()?;
        app.wait_for("id:audio.output")?;
        app.press("id:audio.advanced")?;
        if reduced {
            assert!(!app.screen().matches("id:audio.output")?);
        }
        app.press("id:audio.advanced")?;
        app.wait_for("id:audio.output")?;
        app.press("id:audio.advanced")?;
        app.wait_for_gone("id:audio.output", Duration::from_millis(1200))?;
        app.press("id:audio.advanced")?;
        app.wait_for("id:audio.output")?;
    }
    Ok(())
}

#[test]
fn distinct_native_option_names_and_keyboard_commit() -> Result<(), String> {
    let mut app = start(Root::of::<Center>())?;
    app.press("id:audio.source")?;
    app.wait_for("role:option[浏览器 · 线上会议]")?;
    app.wait_for("role:option[浏览器 · 午后电台]")?;
    app.press_keys(&["down", "enter"])?;
    assert_eq!(
        app.screen().input_text("id:audio.source")?,
        Some("浏览器 · 线上会议")
    );
    Ok(())
}

#[test]
fn selecting_a_submenu_route_updates_the_same_controlled_output() -> Result<(), String> {
    let mut app = start(Root::of::<Center>())?;
    app.press("id:audio.more")?;
    app.hover("id:audio.route")?;
    app.wait_for("id:audio.speakers")?;
    app.press("id:audio.speakers")?;
    app.wait_for_gone("id:audio.route", Duration::from_millis(500))?;
    app.press("id:audio.advanced")?;
    app.wait_for_gone("id:audio.output", Duration::from_millis(1200))?;
    app.press("id:audio.advanced")?;
    assert!(
        app.screen()
            .match_texts("id:audio.output")?
            .iter()
            .any(|s| s == "内置扬声器")
    );
    Ok(())
}

#[test]
fn empty_filter_and_disabled_choices_do_not_write() -> Result<(), String> {
    let mut app = start(Root::of::<Controlled>())?;
    app.press("id:pick")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:pick", "nothing")?;
    app.wait_for("没有匹配")?;
    app.press_key("escape")?;
    assert_eq!(app.screen().input_text("id:pick")?, Some("浏览器"));
    app.press("id:pick")?;
    app.press_key("ctrl+a")?;
    app.type_text("id:pick", "播放器")?;
    app.press_key("enter")?;
    assert!(app.screen().shows("writes []"));
    Ok(())
}
