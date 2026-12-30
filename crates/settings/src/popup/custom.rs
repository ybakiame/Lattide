//! The editor and the panel use the same tree. Only a live panel gets a dock
//! capability and a read-only stream of already evaluated bindings.
use super::*;
use ::ui::motion;
use lattide_config::{CustomWidget, NodeKind, WidgetId, WidgetNode};
use lattide_desktop_shell::widget::{Data, PanelData};
use lattide_desktop_shell::widget::{cover::EDGE, tsx::slider_input};
use nsh_core::element::ImageSrc;
use std::{io::BufRead, rc::Rc};

type Press = Rc<dyn Fn(u16)>;
pub(crate) fn project(
    nodes: Vec<WidgetNode>,
    percent: Option<u8>,
    sample_cover: bool,
    press: impl Fn(u16) + 'static,
) -> AnyElement {
    body(
        nodes,
        signal(Data {
            percent,
            ..Default::default()
        }),
        Some(Rc::new(press)),
        true,
        if sample_cover {
            Artwork::Sample
        } else {
            Artwork::Empty
        },
    )
    .into_element()
}

pub(crate) fn preview(widget: CustomWidget) -> impl IntoElement {
    let sample = Data::sample_for(&widget);
    body(widget.panel, signal(sample), None, false, Artwork::Empty)
}

pub(super) fn panel(dock: Dock, id: WidgetId) -> AnyElement {
    load_theme();
    let win = nsh_core::element::desktop::current_window();
    let Some(widget) = std::fs::read_to_string(lattide_config::path())
        .ok()
        .and_then(|s| lattide_config::Config::parse(&s).ok())
        .and_then(|c| c.custom(id).cloned())
    else {
        win.close();
        return view().into_element();
    };
    let data = signal(Data::default());
    let art = signal(None::<ImageSrc>);
    let nodes = signal((None::<Vec<WidgetNode>>, 0usize));
    let (tx, mut rx) = tokio::sync::watch::channel::<Option<PanelData>>(None);
    std::thread::spawn(move || {
        let mut last_cover = None;
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let Ok(mut value) = serde_json::from_str::<PanelData>(&line) else {
                break;
            };
            if value.reuse_cover {
                value.cover.clone_from(&last_cover);
            } else {
                last_cover.clone_from(&value.cover);
            }
            if tx.send(Some(value)).is_err() {
                break;
            }
        }
    });
    let dismiss = win.clone();
    // Wake the UI only on a new frame. A slow panel skips superseded frames.
    spawn(async move {
        let mut last_cover = None;
        while rx.changed().await.is_ok() {
            let Some(value) = rx.borrow_and_update().clone() else {
                continue;
            };
            if last_cover != value.cover {
                art.set(
                    value
                        .cover
                        .as_ref()
                        .map(|c| ImageSrc::rgba(EDGE, EDGE, c.pixels())),
                );
                last_cover = value.cover;
            }
            data.set(value.data);
            let frame = (value.nodes, value.button_token);
            if nodes.get_untracked() != frame {
                nodes.set(frame)
            }
        }
        dismiss.close();
    });
    let dismiss = win.clone();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| dismiss.close(),
    );
    let position = signal(dock.position);
    let height = signal(484.);
    dock.follow(position, || true, move || height.get());
    let pin = move |value| {
        #[cfg(windows)]
        lattide_desktop_shell::bar::panel_button(dock.owner, dock.generation, 0, 0);
        position.set(crate::popup::DockPosition::initial(value));
    };
    let header = view()
        .flex_row()
        .items_center()
        .gap_1()
        .px_4()
        .py_2()
        .border_b_1()
        .border_color(move || palette().hairline)
        .child(
            view()
                .text_color(move || palette().primary)
                .child(icon::symbol(Lucide::Layers, 18.)),
        )
        .child(
            text(widget.name)
                .ml_1()
                .flex_1()
                .truncate()
                .text_size(scaled_text(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || palette().text),
        )
        .child(dynamic(move || {
            if position.get().pinned() {
                icon::action(
                    palette,
                    "widget-unpin",
                    "取消固定",
                    Lucide::PinOff,
                    move || pin(false),
                )
                .into_element()
            } else {
                icon::action(
                    palette,
                    "widget-pin",
                    "固定到右侧",
                    Lucide::Pin,
                    move || pin(true),
                )
                .into_element()
            }
        }))
        .child(icon::action(
            palette,
            "widget-close",
            "关闭",
            Lucide::X,
            move || win.close(),
        ));
    let press = move |button_token: usize| -> Press {
        Rc::new(move |n| {
            #[cfg(windows)]
            lattide_desktop_shell::bar::panel_button(dock.owner, dock.generation, n, button_token);
            #[cfg(not(windows))]
            let _ = (n, button_token);
        })
    };
    let content = if widget.extension.is_some() {
        dynamic(move || {
            let (current, button_token) = nodes.get();
            let current = current.unwrap_or_default();
            let press = press(button_token);
            untracked(move || {
                body(current, data, Some(press), true, Artwork::Live(art)).into_element()
            })
        })
        .into_element()
    } else {
        body(widget.panel, data, Some(press(0)), false, Artwork::Empty).into_element()
    };
    view()
        .relative()
        .size_full()
        .bg(move || palette().background)
        .child(header)
        .child(
            scroll()
                .flex_1()
                .child(
                    view()
                        .p_4()
                        .child(content)
                        .on_layout(move |r: &Bounds<Points>| {
                            height.set((r.size.height.0 + 52.).max(116.))
                        }),
                ),
        )
        .child(accent_line(show_line))
        .into_element()
}

#[derive(Clone, Copy)]
enum Artwork {
    Empty,
    Sample,
    Live(Signal<Option<ImageSrc>>),
}
impl Artwork {
    fn view(self) -> AnyElement {
        if let Self::Live(src) = self
            && let Some(src) = src.get()
        {
            return image(src)
                .test_id("widget-cover-image")
                .size(px(72.))
                .into_element();
        }
        if matches!(self, Self::Sample) {
            return view()
                .size_full()
                .test_id("widget-cover-sample")
                .bg(move || palette().primary)
                .items_center()
                .justify_center()
                .child(
                    view()
                        .size(px(52.))
                        .rounded_full()
                        .bg(move || palette().panel)
                        .items_center()
                        .justify_center()
                        .child(
                            view()
                                .size(px(18.))
                                .rounded_full()
                                .bg(move || palette().primary)
                                .items_center()
                                .justify_center()
                                .child(
                                    view()
                                        .size(px(5.))
                                        .rounded_full()
                                        .bg(move || palette().panel),
                                ),
                        ),
                )
                .into_element();
        }
        view()
            .size_full()
            .test_id("widget-cover-fallback")
            .items_center()
            .justify_center()
            .bg(move || palette().panel)
            .text_color(move || palette().muted)
            .child(icon::symbol(Lucide::Music, 28.))
            .into_element()
    }
}

#[derive(Default)]
struct Ordinal {
    button: u16,
    slider: u16,
}

fn body(
    nodes: Vec<WidgetNode>,
    data: Signal<Data>,
    press: Option<Press>,
    literal: bool,
    art: Artwork,
) -> impl IntoElement {
    let mut ordinal = Ordinal::default();
    let mut layout = view().gap_3();
    if nodes.is_empty() {
        layout = layout.child(
            text(move || data.with(|d| d.format("{value} {script}")))
                .text_color(move || palette().text),
        );
    }
    for node in nodes {
        layout = layout.child(render(
            node,
            data,
            press.clone(),
            literal,
            art,
            &mut ordinal,
        ));
    }
    layout
}

fn color(value: Option<String>) -> Option<AdaptiveColor> {
    let rgb = u32::from_str_radix(value?.strip_prefix('#')?, 16).ok()?;
    Some(AdaptiveColor::rgb(rgb, rgb))
}

fn render(
    node: WidgetNode,
    data: Signal<Data>,
    press: Option<Press>,
    literal: bool,
    art: Artwork,
    ordinal: &mut Ordinal,
) -> AnyElement {
    use NodeKind::*;
    let fg = color(node.style.foreground);
    let bg = color(node.style.background);
    let radius = f32::from(node.style.radius);
    let gap = f32::from(node.style.gap);
    let t = node.text;
    let value = if literal {
        t.parse::<u8>().ok().filter(|n| *n <= 100)
    } else {
        None
    };
    let label = move || {
        if literal && node.kind == Progress {
            value
                .or_else(|| data.with(|d| d.percent))
                .map_or_else(|| "—".into(), |n| format!("{n}%"))
        } else if literal {
            t.clone()
        } else {
            data.with(|d| d.format(&t))
        }
    };
    let ink = move || fg.unwrap_or_else(|| palette().text);
    let accent = move || fg.unwrap_or_else(|| palette().primary);
    let mut root = view().rounded(px(radius));
    if let Some(fill) = bg
        && node.kind != Button
    {
        root = root.bg(fill).p_2();
    }
    match node.kind {
        Row | Column | List => {
            root = root.gap(px(gap));
            if node.kind == Row {
                root = root.flex_row().items_center();
                if node.children.iter().all(|child| child.icon.is_some()) {
                    root = root.justify_center();
                }
            }
            let has_slider = node.children.iter().any(|child| child.kind == Slider);
            for (i, child) in node.children.into_iter().enumerate() {
                let fixed = matches!(child.kind, Icon | Cover)
                    || child.icon.is_some()
                    || (has_slider && child.kind == Text && !child.truncate);
                let item = render(child, data, press.clone(), literal, art, ordinal);
                if node.kind == Row && !fixed {
                    root = root.child(view().flex_1().min_w(px(0.)).child(item));
                } else {
                    if node.kind == List && i > 0 {
                        root = root.child(view().h(px(1.)).bg(move || palette().hairline));
                    }
                    root = root.child(item);
                }
            }
        }
        Progress => {
            root = root
                .gap_1()
                .child(
                    text(label)
                        .test_id("widget-text")
                        .text_color(ink)
                        .text_size(scaled_text(13.)),
                )
                .child(
                    view()
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(move || palette().hairline)
                        .child(view().h_full().rounded(px(3.)).bg(accent).w(move || {
                            relative(
                                data.with(|d| f32::from(value.or(d.percent).unwrap_or(0)) / 100.),
                            )
                        })),
                );
        }
        Cover => {
            root = root
                .test_id("widget-cover")
                .size(px(72.))
                .flex_shrink_0()
                .overflow_hidden()
                .child(dynamic(move || art.view()));
        }
        Slider => {
            ordinal.slider += 1;
            let index = ordinal.slider;
            let name = label();
            let disabled = node.disabled || press.is_none() || !literal;
            let current = signal(f64::from(node.value.unwrap_or(0)));
            let slider = ::ui::slider(
                (0., 100., 1.),
                move || current.get(),
                move || disabled,
                move || name.clone().into(),
                move |v| current.set(v),
                move |v| {
                    if !disabled && let Some(f) = &press {
                        f(slider_input(index, v.round() as u8));
                    }
                },
                ::ui::SliderStyle {
                    colors: move || ::ui::slider_colors(palette()),
                    thickness: 6.,
                    duration: || motion::FAST_MS,
                },
            );
            root = root
                .w_full()
                .role(AccessibilityRole::Group)
                .test_id(&format!("widget-slider-{}", node.id.unwrap().as_str()))
                .child(slider);
        }
        Button => {
            ordinal.button += 1;
            let n = ordinal.button;
            let spoken = label.clone();
            let content = if let Some(name) = &node.icon {
                root = root.w(px(36.)).flex_shrink_0();
                view()
                    .flex_1()
                    .items_center()
                    .text_color(ink)
                    .child(icon::symbol(symbol(name), 18.))
                    .into_element()
            } else {
                text(label)
                    .truncate()
                    .text_color(ink)
                    .text_size(scaled_text(14.))
                    .into_element()
            };
            root = root.child(
                ::ui::button::surface_button(palette)
                    .test_id(node.id.map_or_else(
                        || "widget-action".to_owned(),
                        |id| format!("widget-action-{}", id.as_str()),
                    ))
                    .height(36.)
                    .radius(radius)
                    .padding(if node.icon.is_some() { 0. } else { 10. }, 0.)
                    .spoken(move || spoken().into())
                    .fill(move || bg.unwrap_or_else(|| palette().panel))
                    .child(content)
                    .on_press(move || {
                        if let Some(f) = &press {
                            f(n)
                        }
                    }),
            );
        }
        Divider => {
            root = root
                .h(px(1.))
                .bg(move || fg.unwrap_or_else(|| palette().hairline))
        }
        Icon => {
            root = root
                .text_color(accent)
                .child(icon::symbol(symbol(&label()), 18.))
        }
        Text | Heading => {
            let heading = node.kind == Heading;
            let mut value = text(label)
                .test_id("widget-text")
                .text_color(ink)
                .text_size(scaled_text(if heading { 17. } else { 14. }));
            if node.truncate {
                value = value.truncate();
            }
            if heading {
                value = value.font_weight(FontWeight::SEMIBOLD);
            }
            root = root.child(value);
        }
    }
    root.into_element()
}

pub(crate) fn symbol(name: &str) -> icon::Icon {
    match name {
        "clock" => Lucide::Clock,
        "calendar" => Lucide::CalendarDays,
        "cpu" => Lucide::Cpu,
        "memory" => Lucide::MemoryStick,
        "volume" => Lucide::Volume2,
        "music" => Lucide::Music,
        "skip-back" => Lucide::SkipBack,
        "play" => Lucide::Play,
        "pause" => Lucide::Pause,
        "skip-forward" => Lucide::SkipForward,
        "window" => Lucide::AppWindow,
        "activity" => Lucide::Activity,
        "battery" => Lucide::Battery,
        "cloud" => Lucide::Cloud,
        "star" => Lucide::Star,
        "terminal" => Lucide::Terminal,
        "settings" => Lucide::Settings,
        "check" => Lucide::Check,
        "pin" => Lucide::Pin,
        _ => Lucide::Layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[component]
    fn PanelControls() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(controls)
            .into_element()
    }
    fn controls() -> impl IntoElement {
        let nodes = serde_json::from_str(
            r#"[
            {"kind":"cover"},
            {"kind":"slider","id":"locked","text":"不可用","value":10,"disabled":true},
            {"kind":"slider","id":"position","text":"播放进度","value":40},
            {"kind":"slider","id":"volume","text":"播放器音量","value":35}
        ]"#,
        )
        .unwrap();
        let last = signal(0_u16);
        view()
            .child(project(nodes, None, false, move |v| last.set(v)))
            .child(text(move || format!("commit {}", last.get())))
    }
    #[test]
    fn keyboard_skips_disabled_sliders_and_commits_to_the_focused_control() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<PanelControls>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        // NSH headless currently delivers raw KeyUp events only in Linux mode.
        cfg.environment.os = nsh_core::platform::Os::Linux;
        cfg.viewport = Size::new(px(260.), px(320.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(2);
        app.wait_for_within("id:widget-cover-fallback", wait)
            .unwrap();
        app.press_key("tab").unwrap();
        for (key, index, value) in [("right", 2, 41), ("end", 3, 100)] {
            app.press_key(key).unwrap();
            app.wait_for_within(&format!("commit {}", slider_input(index, value)), wait)
                .unwrap();
            app.press_key("tab").unwrap();
        }
    }

    #[component]
    fn NarrowPanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let nodes = serde_json::from_str(r#"[{"kind":"row","style":{"gap":12},"children":[
                {"kind":"cover","style":{"radius":12}},
                {"kind":"column","children":[
                    {"kind":"heading","truncate":true,"text":"这是一个很长很长很长的曲目标题 · 现场版 · Long session title"},
                    {"kind":"text","truncate":true,"text":"沿海观察站和午后电台联合制作的特别节目"}
                ]}
            ]}]"#).unwrap();
            let image = signal(None);
            view().child(body(nodes,signal(Data::default()),None,true,Artwork::Live(image)))
                .child(view().test_id("load-art").on_press(move || {
                    image.set(Some(ImageSrc::rgba(EDGE,EDGE,vec![255; (EDGE*EDGE*4) as usize])));
                }).child(text("Load")))
        }).into_element()
    }

    #[test]
    fn late_artwork_keeps_the_title_in_place_on_narrow_panels() {
        for ratio in [1., 2.] {
            let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<NarrowPanel>());
            cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
            cfg.environment.os = nsh_core::platform::Os::Windows;
            cfg.environment.pixel_ratio = ratio;
            cfg.environment.reduce_motion = true;
            cfg.viewport = Size::new(px(240.), px(210.));
            let mut app = nsh_testing::Headless::start(cfg).unwrap();
            app.wait_for("id:widget-cover-fallback").unwrap();
            let title = "id:widget-text >> nth=0";
            let before = app.screen().layout(title).unwrap().unwrap().bounds;
            assert!(
                before.size.width.0 > 0.
                    && before.size.width.0 <= 156.
                    && before.size.height.0 < 32.,
                "{before:?}"
            );
            app.press("id:load-art").unwrap();
            app.wait_for("id:widget-cover-image").unwrap();
            assert_eq!(app.screen().layout(title).unwrap().unwrap().bounds, before);
            assert_eq!(
                app.screen()
                    .layout("id:widget-cover")
                    .unwrap()
                    .unwrap()
                    .bounds
                    .size,
                Size::new(px(72.), px(72.))
            );
        }
    }
}
