use super::*;
use ::ui::motion;
use lattide_desktop_shell::audio::{Output, VolumeWheel, wheel_lines};
use nsh_core::{WheelDelta, WheelEvent};

fn units(delta: WheelDelta, lines: f32) -> i16 {
    let p = delta.points(px(16.));
    if p.y.0.abs() <= p.x.0.abs() {
        return 0;
    }
    (-p.y.0 * 120. / (16. * lines)).round() as i16
}

pub(super) fn wheel_handler(
    ready: impl Fn() -> bool + 'static,
    step: impl Fn() -> i16 + 'static,
    adjust: impl Fn(i16) + 'static,
) -> impl Fn(&WheelEvent) {
    let wheel = stored(VolumeWheel::default());
    move |event: &WheelEvent| {
        if event.modifiers.ctrl || event.modifiers.shift || !ready() {
            return;
        }
        let delta = wheel.with(|w| w.push(units(event.delta, wheel_lines()), step()));
        if delta != 0 {
            adjust(delta);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WheelStep(pub i16);
impl Default for WheelStep {
    fn default() -> Self {
        Self(5)
    }
}

use crate::{
    services::Model,
    ui::{option_button, option_group},
};
use lattide_desktop_shell::services::{
    Command, Device, Domain, Kind, Outcome, Receipt, Snapshot, Status,
};

pub(super) fn controls() -> impl IntoElement {
    mixer(Model::live(&[Domain::Audio]))
}

fn master(model: Model) -> impl IntoElement {
    let primary = computed(move || {
        model
            .snapshot(Domain::Audio)
            .items
            .into_iter()
            .find(|r| r.kind == Kind::Output && r.primary)
            .map(|r| r.id)
    });
    dynamic(move || {
        let id = primary.get();
        let output = signal(Output::Loading);
        effect(move || {
            let s = model.snapshot(Domain::Audio);
            if matches!(model.receipt.get(), Some(Receipt {command: Command::Level(target,_), outcome:Outcome::Pending}) if Some(target)==id)
            {
                return;
            }
            let state = match s.items.iter().find(|r| Some(r.id) == id) {
                Some(r) => Output::Ready {
                    level: r.level.unwrap_or_default(),
                    muted: r.muted.unwrap_or_default(),
                    failed: false,
                },
                None if s.status == Status::Loading => Output::Loading,
                _ => Output::Unavailable,
            };
            if output.get_untracked() != state {
                output.set(state)
            }
        });
        let level = move |v| {
            if let Some(id) = id {
                output.update(|s| {
                    if let Output::Ready { level, .. } = s {
                        *level = v
                    }
                });
                model.request(Command::Level(id, v));
            }
        };
        body(
            true,
            output,
            || global::<WheelStep>().get_untracked().0,
            level,
            move |delta| {
                if let Output::Ready { level: n, .. } = output.get_untracked() {
                    level((i16::from(n) + delta).clamp(0, 100) as u8)
                }
            },
            move |mute| {
                if let Some(id) = id {
                    model.request(Command::Mute(id, mute))
                }
            },
        )
    })
}

// NSH's pointer responder handles the drag without moving keyboard focus.
// Keep the next arrow key on the row that the user just adjusted.
fn focus_thumb(slider: ComponentRef<nsh_base::Slider>) {
    if let Some(api) = slider.api::<nsh_base::SliderApi>() {
        api.focus(None);
    }
}

fn track(model: Model, row: Device, name: String) -> impl IntoElement {
    let id = row.id;
    let live = computed(move || {
        model.data.with(|s| {
            s.iter()
                .flat_map(|s| &s.items)
                .find(|r| r.id == id)
                .map(|r| (r.level.unwrap_or_default(), r.muted.unwrap_or_default()))
        })
    });
    let preview = signal(None::<u8>);
    let level = move || {
        preview
            .get()
            .unwrap_or_else(|| live.get().unwrap_or_default().0)
    };
    let muted = move || live.get().unwrap_or_default().1;
    let label = name.clone();
    let handle = component_ref();
    let slider = ::ui::slider(
        (0., 100., 1.),
        move || f64::from(level()),
        move || live.get().is_none(),
        move || format!("{label} 音量").into(),
        move |v| {
            if preview.get_untracked().is_none() {
                focus_thumb(handle)
            }
            preview.set(Some(v.round() as u8))
        },
        move |v| {
            preview.set(None);
            model.request(Command::Level(id, v.round() as u8));
        },
        ::ui::SliderStyle {
            colors: move || ::ui::slider_colors(palette()),
            thickness: 5.,
            duration: || motion::FAST_MS,
        },
    );
    let title = name.clone();
    let mut line = view()
        .flex_row()
        .gap_2()
        .items_center()
        .min_h(px(32.))
        .child(
            text(name)
                .truncate()
                .flex_1()
                .text_size(scaled_text(14.))
                .text_color(move || palette().text),
        );
    if row.kind == Kind::Output && !row.primary {
        let action = ::ui::button::button(palette, "设为默认")
            .spoken(format!("设为默认输出 {title}"))
            .test_id("mixer-default")
            .on_press(move || model.request(Command::Output(id)));
        line = line.child(action);
    }
    let toggle = ::ui::button::surface_button(palette)
        .test_id("mixer-mute")
        .height(30.)
        .padding(7., 0.)
        .radius(8.)
        .spoken(move || format!("{} {title}", if muted() { "取消静音" } else { "静音" }).into())
        .child(
            view()
                .text_color(move || {
                    if muted() {
                        palette().primary
                    } else {
                        palette().muted
                    }
                })
                .child(dynamic(move || {
                    icon::symbol(
                        if muted() {
                            Lucide::VolumeX
                        } else {
                            Lucide::Volume2
                        },
                        16.,
                    )
                })),
        )
        .on_press(move || model.request(Command::Mute(id, !muted())));
    line = line
        .child(
            text(move || format!("{}%", level()))
                .text_size(scaled_text(13.))
                .text_color(move || palette().primary),
        )
        .child(toggle);
    view().gap_1().child(line).child(
        view()
            .px_3()
            .role(AccessibilityRole::Group)
            .test_id("mixer-slider")
            .child(slider.component_ref(&handle)),
    )
}

fn rows(model: Model, s: Snapshot, outputs: bool) -> impl IntoElement {
    let mut list = view().gap_2().pb_4();
    let mut endpoints: Vec<_> = s.items.iter().filter(|r| r.kind == Kind::Output).collect();
    endpoints.sort_by_key(|r| !r.primary);
    let mut count = 0;
    for r in endpoints {
        if outputs {
            if !r.primary {
                list = list.child(track(model, r.clone(), r.name.clone()));
                count += 1;
            }
            continue;
        }
        let mut apps: Vec<_> = s.items.iter().filter(|v| v.output == Some(r.id)).collect();
        apps.sort_by_key(|v| (v.active != Some(true), v.name.to_lowercase(), v.id));
        if apps.is_empty() {
            continue;
        }
        list = list.child(
            text(if r.primary {
                format!("默认 · {}", r.name)
            } else {
                r.name.clone()
            })
            .truncate()
            .text_size(scaled_text(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(move || palette().muted),
        );
        if apps.iter().any(|app| {
            matches!(
                app.name.to_ascii_lowercase().as_str(),
                "chrome" | "msedge" | "firefox" | "brave" | "opera" | "浏览器"
            )
        }) {
            list = list.child(
                text("共用音频会话的标签页会同时调节")
                    .text_size(scaled_text(12.))
                    .text_color(move || palette().muted),
            );
        }
        for app in &apps {
            let mut name = app.name.clone();
            if apps.iter().filter(|v| v.name == app.name).count() > 1 {
                let index = apps
                    .iter()
                    .filter(|v| v.name == app.name && v.id <= app.id)
                    .count();
                name = format!("{name} · {index}");
            }
            if app.active == Some(false) {
                name.push_str(" · 空闲")
            }
            list = list.child(track(model, (*app).clone(), name));
            count += 1;
        }
    }
    if count == 0 && s.status == Status::Ready {
        list = list.child(
            text(if outputs {
                "没有其他可用的输出设备"
            } else {
                "当前没有应用音频会话"
            })
            .text_color(move || palette().muted)
            .text_size(scaled_text(14.)),
        );
    }
    list
}
pub(crate) fn mixer(model: Model) -> impl IntoElement {
    let outputs = signal(false);
    // Keep controls mounted while levels and mute states are read back.
    let structure = computed(move || {
        let mut data = model.snapshot(Domain::Audio);
        for row in &mut data.items {
            row.level = None;
            row.muted = None;
        }
        data
    });
    let device = move || {
        structure
            .get()
            .items
            .into_iter()
            .find(|r| r.primary)
            .map(|r| r.name)
            .unwrap_or_default()
    };
    view().w_full().child(master(model)).child(
        view()
            .px_5()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        option_group(palette)
                            .child(option_button(
                                palette,
                                "mixer-apps",
                                "应用",
                                move || !outputs.get(),
                                move || outputs.set(false),
                            ))
                            .child(option_button(
                                palette,
                                "mixer-outputs",
                                "输出",
                                move || outputs.get(),
                                move || outputs.set(true),
                            )),
                    )
                    .child(view().flex_1())
                    .child(icon::action(
                        palette,
                        "mixer-settings",
                        "声音设置",
                        Lucide::Settings,
                        move || model.request(Command::SoundSettings),
                    )),
            )
            .child(when(
                move || {
                    let s = structure.get();
                    s.items.iter().any(|r| {
                        r.primary
                            && (outputs.get() || !s.items.iter().any(|a| a.output == Some(r.id)))
                    })
                },
                move || {
                    text(move || format!("默认 · {}", device()))
                        .truncate()
                        .text_size(scaled_text(13.))
                        .text_color(move || palette().primary)
                },
            ))
            .child(model.feedback(Domain::Audio))
            .child(dynamic(move || rows(model, structure.get(), outputs.get()))),
    )
}

fn body(
    keys: bool,
    output: Signal<Output>,
    step: impl Fn() -> i16 + 'static,
    level: impl Fn(u8) + Copy + 'static,
    adjust: impl Fn(i16) + Copy + 'static,
    mute: impl Fn(bool) + Copy + 'static,
) -> impl IntoElement {
    let update = move |v: f64| level(v.round().clamp(0., 100.) as u8);
    let toggle = move || {
        if let Output::Ready { muted, .. } = output.get_untracked() {
            mute(!muted);
        }
    };
    let preview = signal(None::<f64>);
    let value = move || match output.get() {
        Output::Ready { level, .. } => f64::from(level),
        _ => 0.,
    };
    let ready = move || matches!(output.get(), Output::Ready { .. });
    if keys {
        on_key("m", move |_| toggle());
        on_key("up", move |_| update(value() + 2.));
        on_key("down", move |_| update(value() - 2.));
    }
    let handle = component_ref();
    let slider = ::ui::slider(
        (0., 100., 1.),
        move || preview.get().unwrap_or_else(value),
        move || !ready(),
        || "默认输出音量".into(),
        move |v| {
            if preview.get_untracked().is_none() {
                focus_thumb(handle)
            }
            preview.set(Some(v))
        },
        move |v| {
            preview.set(None);
            update(v)
        },
        ::ui::SliderStyle {
            colors: move || ::ui::slider_colors(palette()),
            thickness: 6.,
            duration: || motion::duration(motion::FAST_MS, reduce_motion()),
        },
    );
    view()
        .on_wheel(wheel_handler(ready, step, adjust))
        .px_5()
        .pt(if keys { px(16.) } else { px(4.) })
        .pb_4()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .h(px(32.))
                .child(
                    text(move || match output.get() {
                        Output::Loading => "正在连接音频设备",
                        Output::Unavailable => "没有可用的音频输出",
                        Output::Ready { failed: true, .. } => "调节失败，请重试",
                        Output::Ready { muted: true, .. } => "已静音",
                        _ => "默认输出",
                    })
                    .test_id("volume-status")
                    .text_size(scaled_text(14.))
                    .text_color(move || palette().text)
                    .flex_1(),
                )
                .child(
                    text(move || {
                        if ready() {
                            format!("{}%", preview.get().unwrap_or_else(value))
                        } else {
                            String::new()
                        }
                    })
                    .test_id("volume-level")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(scaled_text(16.))
                    .text_color(move || palette().primary),
                )
                .child(dynamic(move || match output.get() {
                    Output::Ready { muted: true, .. } => icon::action(
                        palette,
                        "volume-unmute",
                        "取消静音",
                        Lucide::Volume2,
                        toggle,
                    )
                    .into_element(),
                    Output::Ready { .. } => {
                        icon::action(palette, "volume-mute", "静音", Lucide::VolumeX, toggle)
                            .into_element()
                    }
                    _ => view().into_element(),
                })),
        )
        .child(
            view()
                .role(AccessibilityRole::Group)
                .test_id("volume-slider")
                .child(slider.component_ref(&handle)),
        )
}

/// Interactive preview with local state only. Never opens an audio endpoint.
pub(crate) fn sample(keys: bool, step: impl Fn() -> i16 + 'static) -> impl IntoElement {
    let state = signal(Output::Ready {
        level: 50,
        muted: false,
        failed: false,
    });
    body(
        keys,
        state,
        step,
        move |v| {
            state.update(|s| {
                if let Output::Ready { level, .. } = s {
                    *level = v
                }
            })
        },
        move |delta| {
            state.update(|s| {
                if let Output::Ready { level, .. } = s {
                    *level = (i16::from(*level) + delta).clamp(0, 100) as u8;
                }
            })
        },
        move |v| {
            state.update(|s| {
                if let Output::Ready { muted, .. } = s {
                    *muted = v
                }
            })
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_windows_wheel_settings() {
        for lines in [1., 3., 7., 20.] {
            assert_eq!(units(WheelDelta::Lines(Point::new(0., -lines)), lines), 120);
            assert_eq!(
                units(WheelDelta::Lines(Point::new(0., 2. * lines)), lines),
                -240
            );
            assert_eq!(
                units(
                    WheelDelta::Points(Point::new(px(0.), px(4. * lines))),
                    lines
                ),
                -30
            );
        }
    }
    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(|| {
                let controls = sample(true, || 5);
                scroll().flex_1().child(controls).child(view().h(px(500.)))
            })
            .into_element()
    }
    #[test]
    fn keyboard_and_buttons_share_the_slider_without_unmuting() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(360.), px(96.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(1);
        app.wait_for_within("50%", wait).unwrap();
        app.press("id:volume-mute").unwrap();
        app.wait_for_within("id:volume-unmute", wait).unwrap();
        let step = 16. * wheel_lines();
        let scroll = |app: &mut nsh_testing::Headless, id: &str, x: f32, y: f32| {
            app.wheel(id, Point::new(px(x * step), px(y * step)))
                .unwrap()
        };
        scroll(&mut app, "id:volume-slider", 0., -1.);
        app.wait_for_within("55%", wait).unwrap();
        scroll(&mut app, "id:volume-status", 0., 2.);
        app.wait_for_within("45%", wait).unwrap();
        scroll(&mut app, "role:adjustable", 1., 0.);
        scroll(&mut app, "id:volume-level", 0., -0.5);
        app.wait_for_within("45%", wait).unwrap();
        scroll(&mut app, "id:volume-slider", 0., -0.5);
        app.wait_for_within("50%", wait).unwrap();
        app.press_key("down").unwrap();
        app.wait_for_within("48%", wait).unwrap();
        app.wait_for_within("已静音", wait).unwrap();
        app.press_key("m").unwrap();
        app.wait_for_within("id:volume-mute", wait).unwrap();
        app.press_key("up").unwrap();
        app.wait_for_within("50%", wait).unwrap();
        app.drag(
            "role:adjustable",
            Point::new(px(190.), px(0.)),
            Default::default(),
        )
        .unwrap();
        app.wait_for_within("100%", wait).unwrap();
        scroll(&mut app, "id:volume-slider", 0., -1.);
        app.wait_for_within("100%", wait).unwrap();
        scroll(&mut app, "id:volume-slider", 0., 22.);
        app.wait_for_within("0%", wait).unwrap();
    }
}

#[cfg(test)]
#[component]
fn MixerPreview() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .content(|| {
            let model = Model::preview();
            scroll().flex_1().child(mixer(model)).child(text(move || {
                model
                    .receipt
                    .get()
                    .map(|r| format!("{:?}", r.command))
                    .unwrap_or_default()
            }))
        })
        .into_element()
}
#[test]
fn mixer_switches_between_sessions_and_other_outputs() {
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<MixerPreview>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(328.), px(464.));
    let mut app = nsh_testing::Headless::start(cfg).unwrap();
    app.wait_for("音乐播放器").unwrap();
    app.wait_for("35%").unwrap();
    app.drag(
        "浏览器 音量",
        Point::new(px(215.), px(0.)),
        Default::default(),
    )
    .unwrap();
    app.wait_for("Level(4, 100)").unwrap();
    app.press_key("down").unwrap();
    // Headless can defer change-end until the thumb loses focus.
    if !app.shows("Level(4, 71)") {
        app.wait_for("71%").unwrap();
        app.press_key("tab").unwrap();
    }
    app.wait_for("Level(4, 71)").unwrap();
    app.wait_for("50%").unwrap();
    app.wait_for("35%").unwrap();
    app.press("id:mixer-outputs").unwrap();
    app.wait_for("蓝牙耳机").unwrap();
    app.press("id:mixer-default").unwrap();
    app.wait_for("Output(2)").unwrap();
    app.press("id:mixer-apps").unwrap();
    app.wait_for("浏览器").unwrap();
    assert!(!app.shows("设为默认"));
}
