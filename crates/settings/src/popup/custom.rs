//! The editor and the panel use the same tree. Only a live panel gets a dock
//! capability and a read-only stream of already evaluated bindings.
use super::*;
mod controls;
mod keyed;
mod layout;
pub(crate) mod records;
pub(crate) mod visual;
use ::ui::motion;
use lattide_config::{CustomWidget, NodeKind, WidgetId, WidgetNode};
use lattide_desktop_shell::widget::{Data, PanelData, PanelMode};
use lattide_desktop_shell::widget::{cover::EDGE, tsx::slider_input};
use nsh_core::element::ImageSrc;
use std::{io::BufRead, rc::Rc};

type Press = Rc<dyn Fn(u16)>;
pub(crate) fn project(
    nodes: impl Fn() -> Vec<WidgetNode> + 'static,
    percent: Option<u8>,
    sample_cover: bool,
    press: impl Fn(u16) + 'static,
) -> AnyElement {
    live_body(
        nodes,
        signal(Data {
            percent,
            ..Default::default()
        }),
        Rc::new(press),
        if sample_cover {
            Artwork::Sample
        } else {
            Artwork::Empty
        },
    )
}

pub(crate) fn preview(widget: CustomWidget) -> impl IntoElement {
    let sample = Data::sample_for(&widget);
    body(widget.panel, signal(sample), None, None, Artwork::Empty)
}

pub(super) fn panel(dock: Dock, id: WidgetId) -> AnyElement {
    load_theme();
    let win = nsh_core::element::desktop::current_window();
    let Some(widget) = std::fs::read_to_string(lattide_config::path())
        .ok()
        .and_then(|s| lattide_config::Config::parse(&s).ok())
        .and_then(|c| {
            c.custom(id)
                .filter(|w| w.extension.is_none() || (c.external_enabled && w.script_enabled))
                .cloned()
        })
    else {
        win.close();
        return view().into_element();
    };
    let data = signal(Data::default());
    let art = signal(None::<ImageSrc>);
    let accent = signal(None::<AdaptiveColor>);
    provide_context(visual::Accent(accent));
    let pictures = signal(visual::Pictures::default());
    provide_context(pictures);
    if let Some(p) = &widget.extension {
        provide_context(records::Source::Live(p.permissions.clone()))
    }
    let mut assets = widget.extension.clone();
    let nodes = signal((None::<Vec<WidgetNode>>, 0usize, 0usize));
    let (tx, mut rx) = tokio::sync::watch::channel::<Option<PanelData>>(None);
    std::thread::spawn(move || {
        let mut last_cover = None;
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let Ok(mut value) = serde_json::from_str::<PanelData>(&line) else {
                break;
            };
            // Resolve deltas before watch coalesces frames.
            value.restore_cover(&mut last_cover);
            if tx.send(Some(value)).is_err() {
                break;
            }
        }
    });
    let position = signal(dock.position);
    // The first delivered frame may already be fixed if the user clicked
    // during process startup. Keep the launch intent through coalescing.
    let mode = signal(if dock.preview {
        PanelMode::Preview
    } else if dock.position.pinned() {
        PanelMode::Sidebar
    } else {
        PanelMode::Popup
    });
    let dismiss = win.clone();
    // Wake the UI only on a new frame. A slow panel skips superseded frames.
    spawn(async move {
        let mut last_cover = None;
        while rx.changed().await.is_ok() {
            let Some(value) = rx.borrow_and_update().clone() else {
                continue;
            };
            let previous = mode.get_untracked();
            if previous != value.mode {
                mode.set(value.mode);
                position.set(DockPosition::initial(value.mode == PanelMode::Sidebar));
                if previous == PanelMode::Preview {
                    dismiss.focus();
                }
            }
            if assets.is_some()
                && value
                    .nodes
                    .as_ref()
                    .is_some_and(|nodes| !WidgetNode::of_kind(nodes, NodeKind::Image).is_empty())
                && let Some(cache) = assets.take().as_ref().and_then(visual::Pictures::installed)
            {
                pictures.set(cache)
            }
            if last_cover != value.cover {
                accent.set(
                    value
                        .cover
                        .as_ref()
                        .and_then(|c| visual::representative(&c.pixels())),
                );
                art.set(
                    value
                        .cover
                        .as_ref()
                        .map(|c| ImageSrc::rgba(EDGE, EDGE, c.pixels())),
                );
                last_cover = value.cover;
            }
            data.set(value.data);
            let frame = (value.nodes, value.button_token, value.mount_token);
            if nodes.get_untracked() != frame {
                nodes.set(frame)
            }
        }
        dismiss.close();
    });
    let close = move || {
        #[cfg(windows)]
        if lattide_desktop_shell::bar::close_panel(dock.owner, dock.generation) {
            return;
        }
        win.close();
    };
    let escape = close.clone();
    on_key_with(
        "escape",
        KeyOptions {
            when: nsh_core::keymap::When::Always,
            ..Default::default()
        },
        move |_| escape(),
    );
    // A click only cancels hover dismissal. Like the volume popup, the
    // focused window closes on blur unless it has docked as a sidebar.
    let body_height = signal(484.);
    let header_height = signal(0.);
    dock.follow(
        position,
        || true,
        move || {
            body_height.get()
                + if show_header(position.get()) {
                    header_height.get()
                } else {
                    0.
                }
        },
    );
    // Move only once the host has transferred the anchor and acknowledged it.
    let pin = move || {
        #[cfg(windows)]
        lattide_desktop_shell::bar::panel_button(dock.owner, dock.generation, 0, 0);
    };
    let name = widget.name;
    let header = when(
        move || show_header(position.get()),
        move || {
            view()
                .on_layout(move |r: &Bounds<Points>| header_height.set(r.size.height.0))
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
                    text(name.clone())
                        .ml_1()
                        .flex_1()
                        .truncate()
                        .text_size(scaled_text(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || palette().text),
                )
                .child(dynamic(move || {
                    if position.get().pinned() {
                        icon::action(palette, "widget-unpin", "取消固定", Lucide::PinOff, pin)
                            .into_element()
                    } else {
                        icon::action(palette, "widget-pin", "固定到侧栏", Lucide::Pin, pin)
                            .into_element()
                    }
                }))
                .child(icon::action(
                    palette,
                    "widget-close",
                    "关闭",
                    Lucide::X,
                    close.clone(),
                ))
        },
    );
    let press = move |mounted: usize| -> Press {
        Rc::new(move |n| {
            let (button_token, group) = nodes.with_untracked(|(_, token, group)| (*token, *group));
            if mounted != group {
                return;
            }
            #[cfg(windows)]
            lattide_desktop_shell::bar::panel_button(dock.owner, dock.generation, n, button_token);
            #[cfg(not(windows))]
            let _ = (n, button_token);
        })
    };
    let content = if widget.extension.is_some() {
        // A play/pause acknowledgement rotates the dispatch token without
        // replacing focused controls. Remount on track, route or control changes.
        let token = computed(move || nodes.with(|(_, _, group)| *group));
        dynamic(move || {
            let press = press(token.get());
            live_body(
                move || nodes.with(|(tree, _, _)| tree.clone().unwrap_or_default()),
                data,
                press,
                Artwork::Live(art),
            )
        })
        .into_element()
    } else {
        body(widget.panel, data, Some(press(0)), None, Artwork::Empty).into_element()
    };
    let opacity = animated_value(if reduce_motion() { 1. } else { 0. });
    if !reduce_motion() {
        let _ = opacity.timing(1., motion::INSTANT_MS, Easing::EaseOut);
    }
    view()
        .bind_opacity(&opacity)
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
                            body_height.set(r.size.height.0.ceil().max(1.))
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
    fn label(self) -> &'static str {
        match self {
            Self::Sample => "模拟媒体封面",
            Self::Live(src) if src.with(Option::is_some) => "当前媒体封面",
            _ => "暂无媒体封面",
        }
    }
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

// Split changing values from the layout so a timer or a slider commit
// does not replace the focused thumb, scroll position, or cover image.
#[derive(Default, PartialEq)]
struct Values {
    labels: Vec<String>,
    charts: Vec<Vec<Option<u8>>>,
    sliders: Vec<u8>,
    icons: Vec<String>,
    routes: keyed::Routes,
    choices: Vec<Option<WidgetId>>,
    reveals: Vec<bool>,
    switches: Vec<bool>,
}

impl Values {
    fn extract(&mut self, nodes: &mut [WidgetNode]) {
        use NodeKind::*;
        for node in nodes {
            if matches!(node.kind, Select | Segmented) {
                self.choices.push(node.selected.take());
            }
            if let Some(visible) = node.visible.as_mut() {
                self.reveals.push(std::mem::take(visible));
            }
            if let Some(checked) = node.checked.as_mut() {
                self.switches.push(std::mem::take(checked))
            }
            if self.routes.extract(node) {
                continue;
            }
            match node.kind {
                Text | Heading | Progress | Badge | StatusDot => {
                    self.labels.push(std::mem::take(&mut node.text))
                }
                Button if node.id.is_some() => {
                    self.labels.push(std::mem::take(&mut node.text));
                    if let Some(icon) = node.icon.as_mut() {
                        self.icons.push(std::mem::take(icon));
                    }
                }
                Chart => self.charts.push(std::mem::take(&mut node.points)),
                Slider => self.sliders.push(node.value.take().unwrap_or_default()),
                _ => {}
            }
            self.extract(&mut node.children);
        }
    }
}

fn live_body(
    nodes: impl Fn() -> Vec<WidgetNode> + 'static,
    data: Signal<Data>,
    press: Press,
    art: Artwork,
) -> AnyElement {
    let frame = computed(move || {
        let mut layout = nodes();
        let mut values = Values::default();
        values.extract(&mut layout);
        (layout, values)
    });
    let layout = computed(move || frame.with(|(tree, _)| tree.clone()));
    dynamic(move || {
        let tree = layout.get();
        untracked(|| body(tree, data, Some(press.clone()), Some(frame), art).into_element())
    })
    .into_element()
}

type Bindings = Memo<(Vec<WidgetNode>, Values)>;

#[derive(Default)]
struct Ordinal {
    label: usize,
    icon: usize,
    button: u16,
    slider: u16,
    list: usize,
    choice: usize,
    chart: usize,
    reveal: usize,
    switch: usize,
}

fn body(
    nodes: Vec<WidgetNode>,
    data: Signal<Data>,
    press: Option<Press>,
    bindings: Option<Bindings>,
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
            bindings,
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
    mut node: WidgetNode,
    data: Signal<Data>,
    press: Option<Press>,
    bindings: Option<Bindings>,
    art: Artwork,
    ordinal: &mut Ordinal,
) -> AnyElement {
    use NodeKind::*;
    let fg = color(node.style.foreground.take());
    let bg = color(node.style.background.take());
    let radius = f32::from(node.style.radius);
    let gap = f32::from(node.style.gap);
    let literal = bindings.is_some();
    let slot = ordinal.label;
    let content = if matches!(node.kind, Text | Heading | Progress | Badge | StatusDot)
        || (node.kind == Button && node.id.is_some())
    {
        ordinal.label += 1;
        bindings.map(|frame| {
            computed(move || frame.with(|(_, v)| v.labels.get(slot).cloned().unwrap_or_default()))
        })
    } else {
        None
    };
    let value = move || {
        content
            .and_then(|s| s.with(|t| t.parse::<u8>().ok().filter(|n| *n <= 100)))
            .or_else(|| {
                if node.bind.is_some() {
                    None
                } else {
                    data.with(|d| d.percent)
                }
            })
    };
    let title = if matches!(
        node.kind,
        Select | Segmented | Menu | Popover | Tooltip | Disclosure | List
    ) {
        String::new()
    } else {
        std::mem::take(&mut node.text)
    };
    let label = move || {
        if literal && node.kind == Progress {
            value().map_or_else(|| "—".into(), |n| format!("{n}%"))
        } else if literal {
            content.map_or_else(|| title.clone(), |s| s.get())
        } else {
            data.with(|d| d.format(&title))
        }
    };
    let cover = use_context::<visual::Accent>();
    let foreground = move || fg.or_else(|| node.tone.map(|tone| visual::ink(tone, cover)));
    let ink = move || foreground().unwrap_or_else(|| palette().text);
    let accent = move || foreground().unwrap_or_else(|| palette().primary);
    let mut root = view().rounded(px(radius));
    if let Some(role) = node.fill {
        root = root.bg(move || visual::fill(role, cover));
    }
    if let Some(fill) = bg
        && node.kind != Button
    {
        root = root.bg(fill);
        if node.layout == Default::default() {
            root = root.p_2();
        }
    }
    root = layout::container(root, node.layout, node.kind, gap);
    match node.kind {
        Chart => {
            use ::ui::data::{Chart as Plot, ChartKind};
            use lattide_config::ChartType as Kind;
            let kind = match node.chart.unwrap() {
                Kind::Sparkline => ChartKind::Sparkline,
                Kind::Line => ChartKind::Line,
                Kind::Bars => ChartKind::Bars,
                Kind::Ring => ChartKind::Ring,
            };
            let slot = ordinal.chart;
            ordinal.chart += 1;
            let points = computed(move || {
                bindings
                    .and_then(|frame| frame.with(|(_, v)| v.charts.get(slot).cloned()))
                    .unwrap_or_else(|| node.points.clone())
            });
            let readout = computed(move || {
                let level = points.with(|p| p.last().copied().flatten());
                format!(
                    "{} · {}",
                    label(),
                    level.map_or_else(|| "暂无数据".to_string(), |n| format!("{n}%"))
                )
            });
            let plot = Plot::new(kind)
                .range(0., 100.)
                .tone(visual::tones(node.tone.or(Some(lattide_config::WidgetTone::Primary))).0);
            root = root
                .gap_1()
                .child(
                    text(move || readout.get())
                        .test_id("widget-chart-value")
                        .text_color(ink)
                        .text_size(scaled_text(13.))
                        .accessibility_elements_hidden(true),
                )
                .child(
                    plot.render(
                        palette,
                        move || points.with(|p| p.iter().map(|v| v.map(f64::from)).collect()),
                        move || SharedString::from(readout.get()),
                    )
                    .test_id("widget-chart"),
                );
        }
        VirtualList => {
            // Defer service acquisition to the mounted region. Closed disclosures
            // must not keep a polling client alive.
            root = root.child(dynamic(move || {
                untracked(|| records::list(node.model.unwrap(), label(), node.filterable))
            }))
        }
        Select | Segmented | Menu => {
            root = root.child(controls::choice(node, ordinal, press, bindings))
        }
        Reveal => {
            let slot = ordinal.reveal;
            ordinal.reveal += 1;
            let visible = move || {
                bindings
                    .and_then(|f| f.with(|(_, v)| v.reveals.get(slot).copied()))
                    .or(node.visible)
                    .unwrap_or_default()
            };
            let guarded = press.map(|send| {
                Rc::new(move |n| {
                    if untracked(visible) {
                        send(n)
                    }
                }) as Press
            });
            let mut body = view().gap(px(gap));
            for child in node.children {
                body = body.child(render(child, data, guarded.clone(), bindings, art, ordinal));
            }
            root = root.child(::ui::chrome::reveal(visible, body));
        }
        Popover | Tooltip | Disclosure => {
            let mut body = view().gap(px(gap));
            for child in node.children {
                body = body.child(render(child, data, press.clone(), bindings, art, ordinal));
            }
            root = root.child(controls::surface(node.kind, node.text, body.into_element()));
        }
        List if node.keyed && bindings.is_some() => {
            let slot = ordinal.list;
            ordinal.list += 1;
            let filter = signal(String::new());
            if node.filterable {
                let query = signal(String::new());
                root = root.child(::ui::search::field(
                    palette,
                    ("widget-filter", node.text),
                    move || query.get(),
                    || false,
                    move |v| filter.set(v.chars().take(128).collect()),
                    move |v| {
                        let s: String = v.chars().take(128).collect();
                        query.set(s.clone());
                        filter.set(s)
                    },
                    move || filter.set(query.get_untracked()),
                ));
            }
            let region = element_ref();
            root = root.gap(px(gap)).element_ref(&region).child(keyed::rows(
                region,
                slot,
                bindings.unwrap(),
                data,
                press,
                art,
                filter,
            ));
        }
        Scroll => {
            let mut children = view().gap(px(gap));
            for child in node.children {
                children =
                    children.child(render(child, data, press.clone(), bindings, art, ordinal));
            }
            root = root.child(scroll().flex_1().child(children));
        }
        Row | Column | List | Grid | Wrap | Stack => {
            if node.kind == Row
                && node.layout.justify.is_none()
                && node.children.iter().all(|child| child.icon.is_some())
            {
                root = root.justify_center();
            }
            let has_slider = node.children.iter().any(|child| child.kind == Slider);
            for (i, child) in node.children.into_iter().enumerate() {
                let fixed = child.layout.width.is_some()
                    || node.layout.justify.is_some()
                    || matches!(child.kind, Icon | Cover)
                    || child.icon.is_some()
                    || (has_slider && child.kind == Text && !child.truncate);
                let item = render(child, data, press.clone(), bindings, art, ordinal);
                if node.kind == Stack && i > 0 {
                    root = root.child(view().absolute().inset_0().child(item));
                } else if node.kind == Row && !fixed {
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
            let region = element_ref();
            let previous = stored(untracked(value));
            effect(move || {
                let current = value();
                if previous.replace(current) != current {
                    ::ui::arrange::animate_reorder(region);
                }
            });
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
                        .element_ref(&region)
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(move || palette().hairline)
                        .child(
                            view()
                                .h_full()
                                .rounded(px(3.))
                                .bg(accent)
                                .w(move || relative(f32::from(value().unwrap_or(0)) / 100.)),
                        ),
                );
        }
        Image => {
            if node.layout.width.is_none() {
                root = root.w(px(64.));
            }
            if node.layout.height.is_none() {
                root = root.h(px(64.));
            }
            root = root
                .overflow_hidden()
                .child(visual::picture(node.src.unwrap_or_default(), label()));
        }
        Badge | StatusDot => {
            root = root.child(visual::status(node.tone, node.kind == Badge, label))
        }
        Cover => {
            root = root
                .test_id("widget-cover")
                .role(AccessibilityRole::Image)
                .accessible(true)
                .optional_label(move || Some(art.label().into()))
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
            let committed = computed(move || {
                bindings
                    .and_then(|frame| {
                        frame.with(|(_, v)| v.sliders.get(usize::from(index - 1)).copied())
                    })
                    .or(node.value)
                    .unwrap_or_default()
            });
            if node.target.is_some() {
                if !disabled
                    && node.volume_wheel == node.target
                    && let Some(f) = press.clone()
                {
                    root = root.on_wheel(super::volume::wheel_handler(
                        || true,
                        || global::<super::volume::WheelStep>().get_untracked().0,
                        move |step| {
                            let current = committed.get_untracked();
                            let next = (i16::from(current) + step).clamp(0, 100) as u8;
                            if next != current {
                                keyed::dispatch(&f, bindings, slider_input(index, next));
                            }
                        },
                    ));
                }
                return root
                    .child(
                        ::ui::setting::NumericField::new(
                            "widget-service-level",
                            name,
                            (0., 100., 1.),
                            "%",
                        )
                        .disabled(move || disabled)
                        .render_committed(
                            palette,
                            move || f64::from(committed.get()),
                            |_| {},
                            move |v| {
                                if let Some(f) = &press {
                                    keyed::dispatch(
                                        f,
                                        bindings,
                                        slider_input(index, v.round() as u8),
                                    );
                                }
                            },
                        ),
                    )
                    .into_element();
            }
            // External snapshots must not move a thumb during pointer capture.
            let draft = signal(None::<f64>);
            let current = move || draft.get().unwrap_or_else(|| f64::from(committed.get()));
            // A rejected commit may leave the published value unchanged.
            // Expire that local override without disturbing a subsequent drag.
            let serial = signal(0u64);
            let slider = ::ui::slider(
                (0., 100., 1.),
                current,
                move || disabled,
                move || name.clone().into(),
                move |v| {
                    serial.set(serial.get_untracked().wrapping_add(1));
                    draft.set(Some(v))
                },
                move |v| {
                    if !disabled && let Some(f) = &press {
                        keyed::dispatch(f, bindings, slider_input(index, v.round() as u8));
                        let stamp = serial.get_untracked();
                        let sent = v.round() as u8;
                        spawn(async move {
                            nsh_core::element::timer(std::time::Duration::from_millis(800)).await;
                            if serial.get_untracked() == stamp
                                && draft
                                    .get_untracked()
                                    .is_some_and(|v| v.round() as u8 == sent)
                            {
                                draft.set(None);
                            }
                        });
                    }
                },
                ::ui::SliderStyle {
                    colors: move || ::ui::slider_colors(palette()),
                    thickness: 6.,
                    duration: || motion::duration(motion::FAST_MS, reduce_motion()),
                },
            );
            root = root
                .w_full()
                // Keep the entire thumb and its focus ring inside the panel
                // at 0 and 100, even when the slider fills a narrow row.
                .px(px(12.))
                .role(AccessibilityRole::Group)
                .test_id(&format!("widget-slider-{}", node.id.unwrap().as_str()))
                .child(slider);
        }
        Button => {
            ordinal.button += 1;
            let n = ordinal.button;
            if let Some(initial) = node.checked {
                let slot = ordinal.switch;
                ordinal.switch += 1;
                let spoken = label.clone();
                return root
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(text(label).flex_1().truncate().text_color(ink))
                    .child(
                        ::ui::switch::switch(
                            palette,
                            move || spoken().into(),
                            move || {
                                bindings
                                    .and_then(|frame| {
                                        frame.with(|(_, v)| v.switches.get(slot).copied())
                                    })
                                    .unwrap_or(initial)
                            },
                            move || node.disabled,
                            move |_| {
                                if let Some(send) = &press {
                                    keyed::dispatch(send, bindings, n)
                                }
                            },
                        )
                        .test_id("widget-switch"),
                    )
                    .into_element();
            }
            if node.disabled {
                return root
                    .child(
                        ::ui::button::button_fn(palette, move || label().into()).disabled(|| true),
                    )
                    .into_element();
            }
            let spoken = label.clone();
            let content = if let Some(name) = &node.icon {
                // Keep the button and its accessibility identity when playback
                // changes its icon and spoken name.
                let graphic = if let (Some(frame), Some(_)) = (bindings, node.id) {
                    let slot = ordinal.icon;
                    ordinal.icon += 1;
                    let current = computed(move || {
                        frame.with(|(_, v)| v.icons.get(slot).cloned().unwrap_or_default())
                    });
                    dynamic(move || icon::symbol(symbol(&current.get()), 18.)).into_element()
                } else {
                    icon::symbol(symbol(name), 18.).into_element()
                };
                root = root.w(px(36.)).flex_shrink_0();
                view()
                    .flex_1()
                    .items_center()
                    .text_color(ink)
                    .child(graphic)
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
                            keyed::dispatch(f, bindings, n)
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
            let size =
                node.layout
                    .font_size
                    .map(f32::from)
                    .unwrap_or(if heading { 17. } else { 14. });
            let mut value = text(label)
                .test_id("widget-text")
                .text_color(ink)
                .text_size(scaled_text(size));
            if node.truncate {
                value = value.truncate();
            }
            if let Some(weight) = node.layout.font_weight {
                value = value.font_weight(FontWeight(weight));
            } else if heading {
                value = value.font_weight(FontWeight::SEMIBOLD);
            }
            root = root.child(value);
        }
    }
    root.into_element()
}

pub(crate) fn symbol(name: &str) -> icon::Icon {
    match name {
        "wifi" => Lucide::Wifi,
        "bluetooth" => Lucide::Bluetooth,
        "speaker" => Lucide::Speaker,
        "headphones" => Lucide::Headphones,
        "mic" => Lucide::Mic,
        "volume-x" => Lucide::VolumeX,
        "search" => Lucide::Search,
        "chevron-down" => Lucide::ChevronDown,
        "chevron-right" => Lucide::ChevronRight,
        "refresh-cw" => Lucide::RefreshCw,
        "power" => Lucide::Power,
        "ellipsis" => Lucide::Ellipsis,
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
    fn StyledPanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("styled").content(||{
            global::<::ui::TextScale>().set(::ui::TextScale(1.25));
            project(||serde_json::from_value(serde_json::json!([
                {"kind":"column","fill":"panel","layout":{"paddingX":12,"paddingY":4,"hoverFill":"inset","focusWithinFill":"accent"},"children":[
                    {"kind":"heading","text":"设备","layout":{"fontSize":16,"fontWeight":500}},
                    {"kind":"button","text":"选择","id":"pick"}
                ]},
                {"kind":"button","text":"退出","id":"leave"}
            ])).unwrap(),None,false, |_| panic!("visual state must not submit a command"))
        }).into_element()
    }

    #[test]
    fn native_group_states_do_not_move_or_activate_the_action() -> Result<(), String> {
        for reduced in [true, false] {
            let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<StyledPanel>());
            cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
            cfg.environment.os = nsh_core::platform::Os::Windows;
            cfg.environment.reduce_motion = reduced;
            let mut app = nsh_testing::Headless::start(cfg).unwrap();
            let group = "id:widget-interactive-group";
            let button = "id:widget-action-pick";
            app.wait_for(button)?;
            let style = app.screen().span_style("text:设备")?;
            assert_eq!(style.font_size, px(20.));
            assert_eq!(style.font_weight, 500);
            let rect = app.screen().layout(group)?.unwrap().bounds;
            let label = app.screen().layout("id:widget-text")?.unwrap().bounds;
            assert_eq!(label.origin.x - rect.origin.x, px(12.));
            assert_eq!(label.origin.y - rect.origin.y, px(4.));
            let bg = |a: &nsh_testing::Headless| -> Result<_, String> {
                Ok(a.screen().view_style(group)?.unwrap().background_color)
            };
            let before = bg(&app)?;
            let bounds = app.screen().layout(button)?.unwrap().bounds;
            app.hover(button)?;
            assert_ne!(before, bg(&app)?, "group hover");
            app.hover("id:widget-action-leave")?;
            assert_eq!(before, bg(&app)?);
            app.press_key("tab")?;
            assert_ne!(before, bg(&app)?, "group focus");
            assert_eq!(bounds, app.screen().layout(button)?.unwrap().bounds);
            app.press_key("tab")?;
            assert_eq!(before, bg(&app)?);
        }
        Ok(())
    }

    #[component]
    fn HistoryChart() -> impl IntoElement {
        nsh_core::element::desktop::window().id("history").content(||{
            let next=signal(false);
            project(move ||serde_json::from_value(serde_json::json!([
              {"kind":"chart","chart":"line","text":"CPU","points":[null,70,if next.get(){Some(0)}else{None}]},
              {"kind":"button","id":"sample","text":"采样"}
            ])).unwrap(),None,false,move |_| next.set(true))
        }).into_element()
    }

    #[test]
    fn history_readout_distinguishes_missing_and_zero_without_remounting() -> Result<(), String> {
        let cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<HistoryChart>());
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("role:image[CPU · 暂无数据]")?;
        let chart = app.screen().id("id:widget-chart")?;
        app.press("id:widget-action-sample")?;
        app.wait_for("role:image[CPU · 0%]")?;
        assert_eq!(chart, app.screen().id("id:widget-chart")?);
        Ok(())
    }

    #[component]
    fn Transport() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("media")
            .content(|| {
                let playing = signal(false);
                project(
                    move || {
                        let (icon, label) = if playing.get() {
                            ("pause", "暂停")
                        } else {
                            ("play", "播放")
                        };
                        serde_json::from_value(serde_json::json!([
                            {"kind":"button","id":"toggle","icon":icon,"text":label},
                            {"kind":"slider","id":"volume","text":"音量","value":66}
                        ]))
                        .unwrap()
                    },
                    None,
                    false,
                    move |_| playing.update(|v| *v = !*v),
                )
            })
            .into_element()
    }
    #[test]
    fn playback_changes_keep_named_button_and_slider_identity() {
        let cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Transport>());
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let button = "id:widget-action-toggle";
        let controls = [button, "id:widget-slider-volume"];
        app.wait_for("role:button[播放]").unwrap();
        let ids = controls.map(|id| app.screen().id(id).unwrap());
        for label in ["暂停", "播放", "暂停"] {
            app.press(button).unwrap();
            app.wait_for(&format!("role:button[{label}]")).unwrap();
            assert_eq!(ids, controls.map(|id| app.screen().id(id).unwrap()));
        }
    }

    #[component]
    fn OutputWheelPanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("wheel").content(||{
            let sent=signal(0u16);
            project(move ||serde_json::from_value(serde_json::json!([
                {"kind":"slider","target":1,"volumeWheel":1,"id":"master","text":"speaker","value":50},
                {"kind":"text","text":format!("commit {}",sent.get())}
            ])).unwrap(),None,false,move|n|sent.set(n))
        }).into_element()
    }

    #[test]
    fn service_wheel_steps_use_the_bound_slider() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<OutputWheelPanel>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(480.), px(300.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let id = "id:widget-service-level >> role:adjustable";
        app.wait_for(id).unwrap();
        let step = 16. * lattide_desktop_shell::audio::wheel_lines();
        app.wheel(id, Point::new(px(step), px(0.))).unwrap();
        app.wait_for("commit 0").unwrap();
        app.wheel(id, Point::new(px(0.), px(-step))).unwrap();
        app.wait_for(&format!("commit {}", slider_input(1, 55)))
            .unwrap();
    }

    #[component]
    fn ReorderingPanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(||{
            let phase=signal(0);
            let sent=signal(0u16);
            on_key_with("f2",KeyOptions {when:nsh_core::keymap::When::Always,..Default::default()},move |_|phase.update(|v|*v+=1));
            project(move ||{
                let slider=|id:&str,value|serde_json::json!({"kind":"slider","rowKey":id,"id":id,"text":"same","value":value});
                let rows=match phase.get(){
                    0=>vec![slider("a",32)],
                    1=>vec![slider("b",32),slider("a",62)],
                    _=>vec![slider("b",32)],
                };
                serde_json::from_value(serde_json::json!([
                    {"kind":"list","keyed":true,"children":rows},
                    {"kind":"text","text":format!("commit {}",sent.get())}
                ])).unwrap()
            },None,false,move|n|sent.set(n))
        }).into_element()
    }

    #[test]
    fn inserting_a_same_name_row_during_capture_keeps_the_original_target() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ReorderingPanel>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.viewport = Size::new(px(260.), px(320.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let a = "id:widget-slider-a >> role:adjustable";
        app.wait_for(a).unwrap();
        let id = app.screen().id(a).unwrap();
        app.drag_and_hold(a, Point::new(px(190.), px(0.)), Default::default())
            .unwrap();
        app.press_key("f2").unwrap();
        app.wait_for("id:widget-slider-b").unwrap();
        assert_eq!(id, app.screen().id(a).unwrap());
        app.drop_held().unwrap();
        let sent = format!("commit {}", slider_input(2, 100));
        app.wait_for(&sent).unwrap();
        app.drag_and_hold(a, Point::new(px(-190.), px(0.)), Default::default())
            .unwrap();
        app.press_key("f2").unwrap();
        app.drop_held().unwrap();
        assert_eq!(app.screen().count(a).unwrap(), 0);
        assert_eq!(app.screen().count(&sent).unwrap(), 1);
    }

    #[component]
    fn PanelControls() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(controls)
            .into_element()
    }
    fn controls() -> impl IntoElement {
        let nodes: Vec<WidgetNode> = serde_json::from_str(
            r#"[
            {"kind":"cover"},
            {"kind":"slider","id":"locked","text":"不可用","value":10,"disabled":true},
            {"kind":"slider","id":"position","text":"播放进度","value":40},
            {"kind":"slider","id":"volume","text":"播放器音量","value":35},
            {"kind":"text","text":"commit 0"}
        ]"#,
        )
        .unwrap();
        let frame = signal(nodes);
        project(
            move || frame.get(),
            None,
            false,
            move |input| {
                let mut nodes = frame.get_untracked();
                let index = usize::from(input & 255);
                let value = (input >> 8) as u8 - 1;
                nodes[index].value = Some(value);
                nodes.last_mut().unwrap().text = format!("commit {input}");
                frame.set(nodes);
            },
        )
    }
    #[test]
    fn dragging_commits_only_on_release_to_the_right_slider() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<PanelControls>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.viewport = Size::new(px(260.), px(320.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(2);
        let mut last = 0;
        for (name, index, dx, end) in [("position", 2, 145., 100), ("volume", 3, -145., 0)] {
            let id = format!("id:widget-slider-{name} >> role:adjustable");
            app.wait_for_within(&id, wait).unwrap();
            app.drag_and_hold(&id, Point::new(px(dx), px(0.)), Default::default())
                .unwrap();
            assert_eq!(app.screen().count(&format!("commit {last}")).unwrap(), 1);
            app.drop_held().unwrap();
            last = slider_input(index, end);
            app.wait_for_within(&format!("commit {last}"), wait)
                .unwrap();
        }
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
        for (index, keys) in [
            (2, [("right", 41), ("right", 42), ("left", 41)]),
            (3, [("end", 100), ("home", 0), ("right", 1)]),
        ] {
            for (key, value) in keys {
                app.press_key(key).unwrap();
                assert_eq!(app.screen().count("role:adjustable").unwrap(), 3);
                app.wait_for_within(&format!("commit {}", slider_input(index, value)), wait)
                    .unwrap();
            }
            app.press_key("tab").unwrap();
        }
    }

    #[component]
    fn ReversiblePanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("reversible").content(||{
            let show=signal(false);
            project(move ||serde_json::from_value(serde_json::json!([
              {"kind":"button","id":"flip","text":"切换"},
              {"kind":"reveal","visible":show.get(),"children":[{"kind":"button","id":"detail","text":"详情"}]}
            ])).unwrap(),None,false,move |_| show.update(|v| *v = !*v))
        }).into_element()
    }

    #[test]
    fn reveal_reverses_without_stale_teardown_or_focus_replacement() -> Result<(), String> {
        for reduced in [false, true] {
            let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ReversiblePanel>());
            cfg.environment.reduce_motion = reduced;
            let mut app = nsh_testing::Headless::start(cfg).unwrap();
            let trigger = "id:widget-action-flip";
            app.wait_for(trigger)?;
            let id = app.screen().id(trigger)?;
            for _ in 0..9 {
                app.press(trigger)?;
            }
            app.wait_for("role:button[详情]")?;
            assert_eq!(app.screen().id(trigger)?, id);
            app.press(trigger)?;
            assert!(!app.screen().matches("role:button[详情]")?);
        }
        Ok(())
    }

    #[component]
    fn InteractivePanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("interactive").content(||{
            let last=signal(0);
            on_key_with("escape",KeyOptions {when:nsh_core::keymap::When::Always,..Default::default()},move |_|last.set(99));
            let body=project(move||serde_json::from_str(r#"[
                {"kind":"segmented","text":"Pages","selected":"one","children":[
                    {"kind":"button","id":"one","text":"One"},{"kind":"button","id":"two","text":"Two"}]},
                {"kind":"button","id":"enabled","text":"Enable","checked":false},
                {"kind":"menu","text":"Actions","children":[{"kind":"menu","text":"More","children":[
                    {"kind":"button","id":"nested","text":"Nested"}]}]},
                {"kind":"list","keyed":true,"filterable":true,"text":"Search","children":[
                    {"kind":"button","id":"left","rowKey":"a","text":"Left"},{"kind":"button","id":"right","rowKey":"b","text":"Right"}]},
                {"kind":"disclosure","text":"More","children":[{"kind":"text","text":"Inside"}]}
            ]"#).unwrap(),None,false,move|v|last.set(v));
            view().child(body).child(text(move||format!("sent {}",last.get())))
        }).into_element()
    }

    #[test]
    fn filter_is_local_and_menu_dismisses_one_level_at_a_time() -> Result<(), String> {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<InteractivePanel>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.reduce_motion = true;
        cfg.environment.os = nsh_core::platform::Os::Linux;
        cfg.viewport = Size::new(px(480.), px(650.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:widget-filter")?;
        app.type_text("id:widget-filter", "rig")?;
        assert!(!app.screen().matches("id:widget-action-left")?);
        assert!(app.screen().shows("sent 0"));
        app.press("id:widget-action-right")?;
        app.wait_for("sent 6")?;
        app.press("id:widget-trigger")?;
        app.wait_for("id:widget-submenu")?;
        app.hover("id:widget-submenu")?;
        app.wait_for("id:widget-menu-command")?;
        app.press_key("escape")?;
        assert!(!app.screen().matches("id:widget-menu-command")?);
        assert!(app.screen().matches("id:widget-submenu")?);
        app.press_key("escape")?;
        assert!(!app.screen().matches("id:widget-submenu")?);
        assert!(app.screen().shows("sent 6"));
        app.press_key("escape")?;
        app.wait_for("sent 99")?;
        app.press("id:widget-switch")?;
        app.wait_for("sent 3")?;
        app.press("id:widget-disclosure")?;
        app.wait_for("Inside")?;
        Ok(())
    }

    #[component]
    fn ResponsivePanel() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(|| {
                let nodes: Vec<WidgetNode> = serde_json::from_str(
                    r#"[{"kind":"scroll","layout":{"height":180},"children":[
                {"kind":"grid","layout":{"columns":2,"minCell":140},"style":{"gap":8},"children":[
                    {"kind":"text","text":"grid A"},
                    {"kind":"text","text":"grid B"}
                ]},
                {"kind":"stack","layout":{"clip":true,"height":32},"children":[
                    {"kind":"text","text":"base"},
                    {"kind":"text","text":"overlay"}
                ]},
                {"kind":"wrap","children":[
                    {"kind":"text","layout":{"width":150},"text":"wide A"},
                    {"kind":"text","layout":{"width":150},"text":"wide B"}
                ]}
            ]}]"#,
                )
                .unwrap();
                project(move || nodes.clone(), None, false, |_| {})
            })
            .into_element()
    }

    #[test]
    fn grid_wrap_and_overlay_use_the_measured_panel_width_at_mixed_dpi() {
        for (width, ratio, narrow) in [(240., 3., true), (380., 1., false)] {
            let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ResponsivePanel>());
            cfg.environment.pixel_ratio = ratio;
            cfg.environment.os = nsh_core::platform::Os::Windows;
            cfg.viewport = Size::new(px(width), px(260.));
            let mut app = nsh_testing::Headless::start(cfg).unwrap();
            app.wait_for("wide B").unwrap();
            let y = |name: &str| {
                app.screen()
                    .layout(name)
                    .unwrap()
                    .unwrap()
                    .bounds
                    .origin
                    .y
                    .0
            };
            assert_eq!(y("grid A") < y("grid B"), narrow);
            assert_eq!(y("base"), y("overlay"));
            assert_eq!(y("wide A") < y("wide B"), narrow);
        }
    }

    #[component]
    fn NarrowPanel() -> impl IntoElement {
        nsh_core::element::desktop::window().id("main").content(|| {
            let nodes: Vec<WidgetNode> = serde_json::from_str(r#"[{"kind":"row","style":{"gap":12},"children":[
                {"kind":"cover","style":{"radius":12}},
                {"kind":"column","children":[
                    {"kind":"heading","truncate":true,"text":"这是一个很长很长很长的曲目标题 · 现场版 · Long session title"},
                    {"kind":"text","truncate":true,"text":"沿海观察站和午后电台联合制作的特别节目"}
                ]}
            ]}]"#).unwrap();
            let image = signal(None);
            view().child(live_body(move ||nodes.clone(),signal(Data::default()),Rc::new(|_| {}),Artwork::Live(image)))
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
            app.wait_for("role:image[暂无媒体封面]").unwrap();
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
            app.wait_for("role:image[当前媒体封面]").unwrap();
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
