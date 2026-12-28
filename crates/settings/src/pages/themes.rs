use super::*;
use ::ui::button::surface_button;
use lattide_config::{Appearance, Rgb, Theme};
use lattide_desktop_shell::bar_palette;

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

fn theme_card(
    state: Editor,
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    theme: Theme,
) -> impl IntoElement {
    let selected = move || state.current().preset == theme;
    let colors = lattide_desktop_shell::bar_palette(Appearance {
        preset: theme,
        ..Default::default()
    });
    let swatch = |rgb| AdaptiveColor::rgb(rgb, rgb);
    surface_button(palette)
        .test_id(id)
        .spoken(move || format!("{title}，{subtitle}").into())
        .selected(selected)
        .flex_1()
        .column()
        .padding(16., 16.)
        .radius(12.)
        .border_width(move || if selected() { 2. } else { 1. })
        .border_color(move || {
            let p = palette();
            if selected() { p.primary } else { p.hairline }
        })
        .fill(move || {
            let p = palette();
            if selected() {
                p.tinted(p.primary)
            } else {
                p.inset.opacity(0.65)
            }
        })
        .child(
            view()
                .w_full()
                .gap_2()
                .items_start()
                .child(
                    view()
                        .w_full()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            view()
                                .size(px(16.))
                                .rounded_full()
                                .bg(swatch(colors.accent))
                                .border_1()
                                .border_color(swatch(colors.base)),
                        )
                        .child(
                            view()
                                .size(px(16.))
                                .rounded_full()
                                .bg(swatch(colors.base))
                                .border_1()
                                .border_color(move || palette().border),
                        )
                        .child(
                            text(title)
                                .text_size(scaled_text(15.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(move || palette().text),
                        ),
                )
                .child(
                    text(subtitle)
                        .text_size(scaled_text(13.5))
                        .text_color(move || palette().muted),
                ),
        )
        .on_press(move || {
            state.apply(Appearance {
                preset: theme,
                ..Default::default()
            })
        })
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
        Theme::Minamo => "Minamo",
        Theme::Yunagi => "Yunagi",
    }
}

fn changes(old: Appearance, new: Appearance) -> String {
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
        .child(
            view()
                .flex_row()
                .gap_3()
                .child(theme_card(
                    state,
                    "theme-minamo",
                    "Minamo · 水面",
                    "青绿点缀，保留窗口过渡",
                    Theme::Minamo,
                ))
                .child(theme_card(
                    state,
                    "theme-yunagi",
                    "Yunagi · 夕凪",
                    "淡紫点缀，关闭窗口过渡",
                    Theme::Yunagi,
                )),
        )
        .child(
            section("主题配色")
                .description("选择预设会重置强调色和底色，保留单独设置的窗口和组件颜色")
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
