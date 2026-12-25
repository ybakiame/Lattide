use super::*;
use ::ui::button::surface_button;
use lattide_config::{Appearance, Rgb, Theme};
use lattide_desktop_shell::bar_palette;

#[derive(Clone, Copy)]
struct Editor {
    draft: Signal<Config>,
    undo: Signal<Option<Appearance>>,
    notice: Signal<String>,
}
impl Editor {
    fn current(self) -> Appearance {
        self.draft.with(Config::appearance)
    }
    fn apply(self, next: Appearance) {
        self.notice.set(String::new());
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

fn dialog() -> FileDialog {
    file_dialog().filter(FileFilter::new("Lattide 主题", ["toml"]))
}

async fn import(state: Editor) -> Result<(), String> {
    if let Some(path) = dialog().title("导入主题预览").open_file().await? {
        let a = blocking(move || Appearance::read(&path))
            .await
            .map_err(|_| "无法读取主题")??;
        state.apply(a);
        state.notice.set("已导入预览".into());
    }
    Ok(())
}
async fn export(state: Editor) -> Result<(), String> {
    let appearance = state.current();
    if let Some(path) = dialog()
        .title("导出主题副本")
        .file_name("Lattide.theme.toml")
        .save_file()
        .await?
    {
        blocking(move || appearance.export(&path))
            .await
            .map_err(|_| "无法写入主题")??;
        state.notice.set("已导出当前配色与预设".into());
    }
    Ok(())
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
    let state = Editor {
        draft,
        undo,
        notice: signal(String::new()),
    };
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
    let action = move |id, label, handler: fn(Editor)| {
        labelled_button(label, id, label, || false, move || handler(state))
    };
    scroll().flex_1().min_h_0().child(
        view()
            .px_7()
            .py_6()
            .gap_4()
            .max_w(px(760.))
            .child(::ui::chrome::page_header(
                palette,
                "主题",
                "保存后应用到桌面。选择预设会还原该预设的配色。",
            ))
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
                    .description("按明暗模式调整对比度，保留单独设置的组件和窗口颜色")
                    .child(row(true, "theme-accent", "强调色"))
                    .child(row(false, "theme-background", "底色"))
                    .child(
                        text(move || {
                            let [a, b] = draft.with(Config::border_overrides);
                            let source = |p| if p { "窗口设置" } else { "主题" };
                            format!("聚焦描边来自{}，失焦描边来自{}", source(a), source(b))
                        })
                        .text_size(scaled_text(13.))
                        .text_color(move || palette().muted)
                        .px_5()
                        .py_3(),
                    ),
            )
            .child(
                view()
                    .gap_2()
                    .child(
                        text(move || changes(saved.with(Config::appearance), state.current()))
                            .text_size(scaled_text(13.5))
                            .text_color(move || palette().text),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(action("theme-import", "导入", |s| {
                                spawn(async move {
                                    if let Err(e) = import(s).await {
                                        s.notice.set(e)
                                    }
                                });
                            }))
                            .child(action("theme-export", "导出", |s| {
                                spawn(async move {
                                    if let Err(e) = export(s).await {
                                        s.notice.set(e)
                                    }
                                });
                            }))
                            .child(view().flex_1())
                            .child(when(
                                move || undo.get().is_some(),
                                move || {
                                    action("theme-undo", "撤销", |s| {
                                        if let Some(a) = s.undo.get() {
                                            s.apply(a);
                                            s.undo.set(None);
                                        }
                                    })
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
                    .child(
                        text(move || {
                            if state.notice.get().is_empty() {
                                "仅分享预设与两种主题色，不含工作区、按键或应用信息".to_string()
                            } else {
                                state.notice.get()
                            }
                        })
                        .test_id("theme-message")
                        .text_color(move || palette().muted)
                        .text_size(scaled_text(13.)),
                    ),
            ),
    )
}
