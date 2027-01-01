use super::*;
use lattide_config::{Appearance, DesktopPreset, PresetPreview};
use std::rc::Rc;

struct Review {
    before: Config,
    preview: PresetPreview,
}

#[derive(Clone, Copy)]
pub(crate) struct Editor {
    draft: Signal<Config>,
    undo_theme: Signal<Option<Appearance>>,
    review: Signal<Option<Rc<Review>>>,
    applied: Signal<bool>,
    message: Signal<String>,
}

impl Editor {
    pub(crate) fn new(
        draft: Signal<Config>,
        saved: Signal<Config>,
        undo_theme: Signal<Option<Appearance>>,
    ) -> Self {
        let editor = Self {
            draft,
            undo_theme,
            review: signal_with(None, SignalEquals::Never),
            applied: signal(false),
            message: signal(String::new()),
        };
        effect(move || {
            saved.with(|_| ());
            editor.clear();
        });
        editor
    }

    fn clear(self) {
        self.review.set(None);
        self.applied.set(false);
        self.message.set(String::new());
    }

    fn load(self, src: &str) -> Result<(), String> {
        let before = self.draft.get_untracked();
        let preview = DesktopPreset::preview(src, &before)?;
        self.clear();
        self.review.set(Some(Rc::new(Review { before, preview })));
        Ok(())
    }

    fn apply(self) {
        let Some(r) = self.review.get_untracked() else {
            return;
        };
        let undo = self.applied.get_untracked();
        let (expected, next) = if undo {
            (&r.preview.candidate, &r.before)
        } else {
            (&r.before, &r.preview.candidate)
        };
        if !self.draft.with_untracked(|c| c == expected) {
            self.clear();
            self.message.set("草稿已更改，请重新预览。".into());
            return;
        }
        self.undo_theme.set(None);
        self.draft.set(next.clone());
        if undo {
            self.clear();
            self.message.set("已撤销预设。".into());
        } else {
            self.applied.set(true);
            self.message.set("已应用到草稿，保存后生效。".into());
        }
    }

    fn choose(self, export: bool) {
        spawn(async move {
            let result = async {
                let dialog = file_dialog().filter(FileFilter::new("Lattide 桌面预设", ["toml"]));
                if export {
                    if let Some(path) = dialog
                        .title("导出桌面预设")
                        .file_name("desktop.preset.toml")
                        .save_file()
                        .await?
                    {
                        let src = self.draft.with_untracked(DesktopPreset::export)?;
                        blocking(move || transfer::write(&path, &src))
                            .await
                            .map_err(|_| "导出失败")??;
                        self.message.set("已导出当前草稿的桌面预设。".into());
                    }
                } else if let Some(path) = dialog.title("预览桌面预设").open_file().await? {
                    let src = blocking(move || transfer::read(&path))
                        .await
                        .map_err(|_| "读取失败")??;
                    self.load(&src)?;
                }
                Ok::<_, String>(())
            }
            .await;
            if let Err(e) = result {
                if !export && !self.applied.get_untracked() {
                    self.clear();
                }
                self.message.set(e);
            }
        });
    }
}

fn changes(old: &Config, new: &Config) -> String {
    let mut rows = Vec::new();
    if old.appearance() != new.appearance() {
        rows.push(themes::changes(old.appearance(), new.appearance()));
    }
    if old.gap != new.gap {
        rows.push(format!("窗口间距 {} → {}", old.gap, new.gap));
    }
    if old.column_width != new.column_width {
        rows.push(format!(
            "默认列宽 {}% → {}%",
            old.column_width, new.column_width
        ));
    }
    for (changed, label) in [
        (old.interface != new.interface, "界面风格与密度"),
        (old.panels != new.panels, "面板样式"),
        (old.tabs != new.tabs, "列标签"),
        (old.width_presets != new.width_presets, "列宽档位"),
        (
            old.center != new.center || old.center_single != new.center_single,
            "居中方式",
        ),
        (
            old.page_columns != new.page_columns || old.workspace_layouts != new.workspace_layouts,
            "工作区布局",
        ),
        (
            old.bar_floating != new.bar_floating
                || old.bar_margin != new.bar_margin
                || old.bar_radius != new.bar_radius,
            "状态栏形状",
        ),
        (old.widget_styles != new.widget_styles, "组件样式"),
        (old.title_action != new.title_action, "标题点击动作"),
    ] {
        if changed {
            rows.push(label.to_string());
        }
    }
    if old.bar != new.bar {
        rows.push(
            if new.bar {
                "显示状态栏"
            } else {
                "隐藏状态栏"
            }
            .into(),
        );
    }
    let names = |c: &Config, zone: &[lattide_config::Widget]| {
        if zone.is_empty() {
            return "空".to_string();
        }
        zone.iter()
            .map(|&w| bar_editor::name(c, w).to_string())
            .collect::<Vec<_>>()
            .join("、")
    };
    for ((zone, from), to) in ["左侧", "中间", "右侧"]
        .into_iter()
        .zip(old.bar_zones())
        .zip(new.bar_zones())
    {
        if from != to {
            let (a, b) = (names(old, &from), names(new, &to));
            rows.push(if a == b {
                format!("{zone}  同名组件的实例或顺序已更改")
            } else {
                format!("{zone}  {a} → {b}")
            });
        }
    }
    if old.bar_zones() == new.bar_zones()
        && (old.widgets != new.widgets
            || old.widgets_left != new.widgets_left
            || old.widgets_middle != new.widgets_middle
            || old.bar_media != new.bar_media)
    {
        rows.push("媒体组件位置或可见性".into());
    }
    if rows.is_empty() {
        "与当前草稿一致".into()
    } else {
        rows.join("\n")
    }
}

pub(super) fn page(editor: Editor) -> impl IntoElement {
    view()
        .gap_4()
        .child(
            section("桌面预设")
                .description(
                    "分享配色、面板、状态栏和窗口布局偏好。扩展需要单独安装，参数和授权留在本机。",
                )
                .child(setting_row(
                    palette,
                    "当前草稿",
                    named_button(
                        "导出预设",
                        "preset-export",
                        || false,
                        move || editor.choose(true),
                    ),
                ))
                .child(
                    setting_row(
                        palette,
                        "从文件导入",
                        named_button(
                            "选择预设",
                            "preset-open",
                            || false,
                            move || editor.choose(false),
                        ),
                    )
                    .divided(true),
                ),
        )
        .child(when(
            move || editor.message.with(|s| !s.is_empty()),
            move || {
                text(move || editor.message.get())
                    .test_id("preset-status")
                    .text_size(scaled_text(14.))
                    .text_color(move || palette().text)
            },
        ))
        .child(dynamic(move || {
            let Some(r) = editor.review.get() else {
                return view().into_element();
            };
            let applied = editor.applied.get();
            let next = &r.preview.candidate;
            if !editor
                .draft
                .with(|c| c == if applied { next } else { &r.before })
            {
                return text("草稿已更改，请重新预览。")
                    .text_color(move || palette().muted)
                    .text_size(scaled_text(14.))
                    .test_id("preset-stale")
                    .into_element();
            }
            if applied {
                return named_button("撤销预设", "preset-undo", || false, move || editor.apply())
                    .into_element();
            }
            let mut details =
                section("预览更改").child(section_note("preset-changes", changes(&r.before, next)));
            if !r.preview.conflicts.is_empty() {
                details = details.child(section_note(
                    "preset-conflicts",
                    format!(
                        "保留本机状态栏。请在状态栏设置中核对扩展后重新预览。\n{}",
                        r.preview.conflicts.join("\n")
                    ),
                ));
            }
            let mut actions = view().flex_row().justify_end().gap_2().child(named_button(
                "取消",
                "preset-cancel",
                || false,
                move || editor.clear(),
            ));
            if r.before != *next {
                actions = actions.child(named_button(
                    "应用到草稿",
                    "preset-apply",
                    || false,
                    move || editor.apply(),
                ));
            }
            view()
                .gap_3()
                .child(desktop_preview(signal(next.clone())))
                .child(details)
                .child(actions)
                .into_element()
        }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::{DEFAULT, ExtensionRef, Theme};

    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("presets")
            .content(|| {
                let base = Config::parse(DEFAULT).unwrap();
                let draft = signal(base.clone());
                let saved = signal(base);
                let editor = Editor::new(draft, saved, signal(None));
                let load = move || {
                    let mut sender = Config::parse(DEFAULT).unwrap();
                    sender.set_theme(Theme::Graphite);
                    sender.gap = 18;
                    sender
                        .add_extension(
                            ExtensionRef {
                                id: "org.lattide.now-playing".into(),
                                version: "0.6.0".into(),
                                revision: "c".repeat(64),
                                ..Default::default()
                            },
                            "听见".into(),
                            vec![],
                        )
                        .unwrap();
                    editor
                        .load(&DesktopPreset::export(&sender).unwrap())
                        .unwrap()
                };
                view()
                    .size_full()
                    .child(text(move || format!("draft {}", draft.with(|c| c.gap))))
                    .child(named_button("载入", "test-load", || false, load))
                    .child(named_button(
                        "修改",
                        "test-edit",
                        || false,
                        move || draft.update(|c| c.gap = 20),
                    ))
                    .child(named_button(
                        "保存",
                        "test-save",
                        || false,
                        move || saved.set(draft.get_untracked()),
                    ))
                    .child(page(editor))
            })
            .into_element()
    }

    #[test]
    fn preview_then_cancel_apply_undo_and_invalidate() -> Result<(), String> {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(520.), px(980.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:preset-open")?;
        app.press("id:test-load")?;
        app.wait_for("id:preset-conflicts")?;
        app.wait_for("id:preset-changes")?;
        app.wait_for("draft 10")?;
        app.press("id:preset-cancel")?;
        assert!(!app.shows("id:preset-apply"));
        app.press("id:test-load")?;
        app.press("id:preset-apply")?;
        app.wait_for("draft 18")?;
        app.press("id:preset-undo")?;
        app.wait_for("draft 10")?;
        app.press("id:test-load")?;
        app.press("id:test-edit")?;
        app.wait_for("id:preset-stale")?;
        assert!(!app.shows("id:preset-apply"));
        app.press("id:test-load")?;
        app.press("id:preset-apply")?;
        app.wait_for("draft 18")?;
        app.press("id:test-edit")?;
        assert!(!app.shows("id:preset-undo"));
        app.press("id:test-load")?;
        app.press("id:preset-apply")?;
        app.press("id:test-save")?;
        assert!(!app.shows("id:preset-undo"));
        Ok(())
    }
}
