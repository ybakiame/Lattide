use super::*;
use ::ui::motion;
use lattide_desktop_shell::audio::{Audio, Output, VolumeWheel, wheel_lines};
use nsh_core::{WheelDelta, WheelEvent};

fn units(delta: WheelDelta, lines: f32) -> i16 {
    let p = delta.points(px(16.));
    if p.y.0.abs() <= p.x.0.abs() {
        return 0;
    }
    (-p.y.0 * 120. / (16. * lines)).round() as i16
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WheelStep(pub i16);
impl Default for WheelStep {
    fn default() -> Self {
        Self(5)
    }
}

pub(crate) fn controls(keys: bool) -> impl IntoElement {
    let audio = stored(Audio::connect());
    let output = signal(Output::Loading);
    let refresh = move || {
        let next = audio.with(|a| a.read());
        if next != output.get_untracked() {
            output.set(next)
        }
    };
    set_interval(Duration::from_millis(80), refresh);
    body(
        keys,
        output,
        || global::<WheelStep>().get_untracked().0,
        move |level| {
            audio.with(|a| a.level(level));
            refresh();
        },
        move |delta| {
            audio.with(|a| a.adjust(delta));
            refresh();
        },
        move |muted| {
            audio.with(|a| a.mute(muted));
            refresh();
        },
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
    let wheel = stored(VolumeWheel::default());
    let slider = ::ui::slider(
        (0., 100., 1.),
        value,
        move || !ready(),
        || "默认输出音量".into(),
        update,
        |_| {},
        ::ui::SliderStyle {
            colors: move || ::ui::slider_colors(palette()),
            thickness: 6.,
            duration: || motion::duration(motion::FAST_MS, reduce_motion()),
        },
    );
    view()
        .on_wheel(move |event: &WheelEvent| {
            if event.modifiers.ctrl || event.modifiers.shift || !ready() {
                return;
            }
            let delta = wheel.with(|w| w.push(units(event.delta, wheel_lines()), step()));
            if delta != 0 {
                adjust(delta)
            }
        })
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
                            format!("{}%", value())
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
                .child(slider),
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
