use super::*;
use ::ui::{
    form::{Choice, SelectItem, aligned_row},
    scale::{self, Density, VisualStyle},
};
use lattide_config::{Appearance, Rgb, Theme};
use lattide_desktop_shell::bar_palette;
use nsh_ui_palette::operator::ThemeId;

#[derive(Clone, Copy)]
struct Editor {
    draft: Signal<Config>,
    undo: Signal<Option<Appearance>>,
}
impl Editor {
    fn current(self) -> Appearance {
        self.draft.with(Config::appearance)
    }
    fn apply(self, next: Appearance) {
        let current = self.current();
        if current != next {
            self.undo.set(Some(current));
            self.draft.update(|c| c.set_appearance(next));
        }
    }
}

fn with_color(mut a: Appearance, accent: bool, color: Rgb) -> Appearance {
    if accent {
        a.colors.accent = Some(color)
    } else {
        a.colors.background = Some(color)
    }
    a
}

fn name(preset: Theme) -> &'static str {
    match preset {
        Theme::SeaSalt => "海盐蓝",
        Theme::Graphite => "石墨紫",
        Theme::Teal => "青瓷绿",
        Theme::Linen => "亚麻纸",
        Theme::Ink => "墨水灰",
        Theme::Custom => "自定义",
    }
}

fn shared_preset(id: ThemeId) -> Theme {
    match id {
        ThemeId::SeaSalt => Theme::SeaSalt,
        ThemeId::Graphite => Theme::Graphite,
        ThemeId::Teal => Theme::Teal,
        ThemeId::Linen => Theme::Linen,
        ThemeId::Ink => Theme::Ink,
        ThemeId::Custom => Theme::Custom,
    }
}

fn interface(state: Editor) -> impl IntoElement {
    let draft = state.draft;
    let themes = || ThemeId::ALL.into_iter().map(shared_preset);
    let row = |label, control: AnyElement| aligned_row(palette, label, || None, control, || None);
    let picker = |id, label| Choice::new(id, label).full_width();
    view()
        .w_full()
        .max_w(px(scale::FORM))
        .gap(scale::field_gap)
        .child(row(
            "桌面配色",
            picker("theme-preset", "桌面配色")
                .render(
                    palette,
                    move || themes().map(|t| SelectItem::new(t.id(), name(t))).collect(),
                    move || state.current().preset.id().into(),
                    move |key| {
                        if let Some(preset) = themes().find(|t| t.id() == key) {
                            let colors = if preset == Theme::Custom {
                                state.current().colors
                            } else {
                                Default::default()
                            };
                            state.apply(Appearance { preset, colors });
                        }
                    },
                )
                .into_element(),
        ))
        .child(row(
            "视觉风格",
            picker("interface-style", "视觉风格")
                .render(
                    palette,
                    || {
                        VisualStyle::ALL
                            .map(|v| {
                                SelectItem::new(
                                    v.id(),
                                    match v {
                                        VisualStyle::Soft => "柔和",
                                        VisualStyle::Minimal => "极简",
                                        VisualStyle::Standard => "标准",
                                    },
                                )
                            })
                            .to_vec()
                    },
                    move || draft.with(|c| c.interface.style.clone()),
                    move |key| draft.update(|c| c.interface.style = key.into()),
                )
                .into_element(),
        ))
        .child(row(
            "界面密度",
            picker("interface-density", "界面密度")
                .render(
                    palette,
                    || {
                        Density::ALL
                            .map(|v| {
                                SelectItem::new(
                                    v.id(),
                                    match v {
                                        Density::Compact => "紧凑",
                                        Density::Comfortable => "宽松",
                                        Density::Standard => "标准",
                                    },
                                )
                            })
                            .to_vec()
                    },
                    move || draft.with(|c| c.interface.density.clone()),
                    move |key| draft.update(|c| c.interface.density = key.into()),
                )
                .into_element(),
        ))
        .child(row(
            "设置窗口文字",
            picker("interface-text", "设置窗口文字")
                .render(
                    palette,
                    || {
                        [100, 110, 125]
                            .map(|n| SelectItem::new(n.to_string(), format!("{n}%")))
                            .to_vec()
                    },
                    move || draft.with(|c| c.interface.text_percent.to_string()),
                    move |key| {
                        if let Ok(n) = key.parse() {
                            draft.update(|c| c.interface.text_percent = n)
                        }
                    },
                )
                .into_element(),
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(scale::field_gap)
                .min_h(|| scale::ControlSize::Regular.height())
                .child(
                    scale::Type::Label
                        .apply("窗口动效")
                        .w(px(scale::FORM_LABEL))
                        .text_color(move || palette().text),
                )
                .child(motion_switch(draft, "desktop-motion")),
        )
}

pub(super) fn changes(old: Appearance, new: Appearance) -> String {
    let mut diff = vec![];
    if old.preset != new.preset {
        diff.push(format!("{} → {}", name(old.preset), name(new.preset)));
    }
    for (key, a, b) in [
        ("强调色", old.colors.accent, new.colors.accent),
        ("底色", old.colors.background, new.colors.background),
    ] {
        let describe = |v: Option<Rgb>| v.map(String::from).unwrap_or_else(|| "预设".into());
        if a != b {
            diff.push(format!("{key} {} → {}", describe(a), describe(b)));
        }
    }
    if diff.is_empty() {
        format!("{} · 与已保存的主题一致", name(new.preset))
    } else {
        diff.join("   ")
    }
}

pub fn page(
    draft: Signal<Config>,
    saved: Signal<Config>,
    undo: Signal<Option<Appearance>>,
) -> impl IntoElement {
    let state = Editor { draft, undo };
    let sample = signal(draft.get());
    let pending = signal(None::<(bool, Rgb)>);
    effect(move || {
        let mut c = draft.get();
        if let Some((accent, rgb)) = pending.get() {
            c.set_appearance(with_color(c.appearance(), accent, rgb));
        }
        sample.set(c);
    });
    let row = move |accent: bool, id, label| {
        let current = move || {
            let c = state.current().colors;
            if accent { c.accent } else { c.background }
        };
        let value = move || {
            current().map(String::from).unwrap_or_else(|| {
                let p = bar_palette(Appearance {
                    preset: state.current().preset,
                    ..Default::default()
                });
                format!("#{:06X}", if accent { p.accent } else { p.base })
            })
        };
        let show = ::ui::picker::frame_preview(move |v| pending.set(Some((accent, v))));
        setting_row(
            palette,
            label,
            ::ui::picker::color_button(
                palette,
                id,
                label,
                color_labels(),
                value,
                move |v| {
                    show(v.map(Rgb::from_rgb));
                    if v.is_none() {
                        pending.set(None);
                    }
                },
                move |s| {
                    if let Ok(color) = Rgb::try_from(s) {
                        state.apply(with_color(state.current(), accent, color))
                    }
                },
            ),
        )
        .help(move || -> SharedString {
            if current().is_some() {
                "自定义".into()
            } else {
                format!("跟随 {}", name(state.current().preset)).into()
            }
        })
        .divided(true)
    };
    let restore = move || state.apply(saved.with(Config::appearance));
    view()
        .gap_4()
        .child(super::desktop_preview(sample))
        .child(interface(state))
        .child(
            section("主题配色")
                .description("选择固定配色会重置强调色和底色，保留窗口和组件单独指定的颜色。")
                .child(row(true, "theme-accent", "强调色"))
                .child(row(false, "theme-background", "底色"))
                .child(section_note("theme-border-status", move || {
                    match draft.with(Config::border_overrides) {
                        [true, true] => "聚焦与失焦边框均已单独设置",
                        [true, false] => "聚焦边框已单独设置",
                        [false, true] => "失焦边框已单独设置",
                        [false, false] => "窗口边框跟随主题",
                    }
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view().flex_1().min_w_0().child(
                        text(move || changes(saved.with(Config::appearance), state.current()))
                            .test_id("theme-changes")
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().muted),
                    ),
                )
                .child(when(
                    move || undo.get().is_some(),
                    move || {
                        named_button(
                            "撤销",
                            "theme-undo",
                            || false,
                            move || {
                                if let Some(a) = undo.get() {
                                    state.apply(a);
                                    undo.set(None);
                                }
                            },
                        )
                    },
                ))
                .child(labelled_button(
                    "还原主题",
                    "theme-restore",
                    "还原已保存的主题",
                    || false,
                    restore,
                )),
        )
}
