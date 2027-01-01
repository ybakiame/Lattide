use super::*;
use ::ui::form::{Choice, SelectItem};
use lattide_config::{
    Appearance, DesktopPreset, PresetPart, PresetPreview, PresetSelection, WidgetId, Zone,
};
use std::rc::Rc;

struct Review {
    before: Config,
    preset: DesktopPreset,
    full: PresetPreview,
}

#[derive(Clone, Copy)]
pub(crate) struct Editor {
    draft: Signal<Config>,
    undo_theme: Signal<Option<Appearance>>,
    review: Signal<Option<Rc<Review>>>,
    selection: Signal<PresetSelection>,
    applied: Signal<Option<Config>>,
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
            selection: signal(PresetSelection::default()),
            applied: signal(None),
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
        self.selection.set(PresetSelection::default());
        self.applied.set(None);
        self.message.set(String::new());
    }

    fn load(self, src: &str) -> Result<(), String> {
        let before = self.draft.get_untracked();
        let preset = DesktopPreset::parse(src)?;
        let full = preset.merge(&before, &PresetSelection::default())?;
        self.clear();
        self.review.set(Some(Rc::new(Review {
            before,
            preset,
            full,
        })));
        Ok(())
    }

    fn apply(self) {
        let Some(r) = self.review.get_untracked() else {
            return;
        };
        let applied = self.applied.get_untracked();
        if !self
            .draft
            .with_untracked(|c| c == applied.as_ref().unwrap_or(&r.before))
        {
            self.clear();
            self.message.set("草稿已更改，请重新预览。".into());
            return;
        }
        if applied.is_some() {
            self.draft.set(r.before.clone());
            self.clear();
            self.message.set("已撤销预设。".into());
        } else {
            match self
                .selection
                .with_untracked(|s| r.preset.merge(&r.before, s))
            {
                Ok(p) if p.candidate != r.before => {
                    self.applied.set(Some(p.candidate.clone()));
                    self.draft.set(p.candidate);
                    self.message.set("已应用到草稿，保存后生效。".into());
                }
                Ok(_) => return,
                Err(message) => {
                    self.message.set(message);
                    return;
                }
            }
        }
        self.undo_theme.set(None);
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
                if !export && self.applied.with_untracked(Option::is_none) {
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
            .map(|&w| bar_editor::preview_name(c, w))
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
            rows.push(format!("{zone}  {a} → {b}"));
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
            let stale = editor.applied.with(|applied| {
                editor
                    .draft
                    .with(|draft| draft != applied.as_ref().unwrap_or(&r.before))
            });
            if stale {
                return text("草稿已更改，请重新预览。")
                    .text_color(move || palette().muted)
                    .text_size(scaled_text(14.))
                    .test_id("preset-stale")
                    .into_element();
            }
            if editor.applied.with(Option::is_some) {
                return named_button("撤销预设", "preset-undo", || false, move || editor.apply())
                    .into_element();
            }
            review(editor, r).into_element()
        }))
}

fn review(editor: Editor, r: Rc<Review>) -> impl IntoElement {
    use PresetPart::*;
    let old = &r.before;
    let new = &r.full.candidate;
    let parts = [
        (
            Theme,
            "preset-theme",
            "配色",
            old.appearance() != new.appearance(),
        ),
        (
            Interface,
            "preset-interface",
            "界面",
            old.interface != new.interface,
        ),
        (Panels, "preset-panels", "面板", old.panels != new.panels),
        (Spacing, "preset-gap", "间距", old.gap != new.gap),
        (
            Columns,
            "preset-columns",
            "列宽与居中",
            old.column_width != new.column_width
                || old.width_presets != new.width_presets
                || old.center != new.center
                || old.center_single != new.center_single,
        ),
        (
            Workspaces,
            "preset-workspaces",
            "工作区布局",
            old.page_columns != new.page_columns || old.workspace_layouts != new.workspace_layouts,
        ),
        (Tabs, "preset-tabs", "列标签", old.tabs != new.tabs),
        (
            Bar,
            "preset-bar",
            "状态栏",
            Page::Bar.changed(old, new) || !r.full.conflicts.is_empty(),
        ),
    ];
    let selection = editor.selection;
    let mut body = view().gap_3();
    if parts.iter().any(|p| p.3) {
        let mut options = view().flex_row().flex_wrap().gap_2().px_4().py_3();
        for (part, id, label, changed) in parts {
            if changed {
                options = options.child(named_button(
                    label,
                    id,
                    move || selection.with(|s| !s.excluded.contains(&part)),
                    move || {
                        selection.update(|s| {
                            if !s.excluded.insert(part) {
                                s.excluded.remove(&part);
                            }
                        })
                    },
                ));
            }
        }
        body = body.child(
            section("选择导入项")
                .description("只应用选中的项目，其余保留当前草稿。")
                .child(options),
        );
    }
    if r.full
        .slots
        .iter()
        .any(|s| s.needs_choice() && !s.candidates.is_empty())
    {
        let review = r.clone();
        body = body.child(when(
            move || selection.with(|s| !s.excluded.contains(&Bar)),
            move || bindings(selection, &review).into_element(),
        ));
    }
    body.child(dynamic(move || {
        let result = selection.with(|s| r.preset.merge(&r.before, s));
        let preview = match result {
            Ok(p) => p,
            Err(e) => return section_note("preset-error", e).into_element(),
        };
        let next = preview.candidate;
        let mut details =
            section("预览更改").child(section_note("preset-changes", changes(&r.before, &next)));
        if !preview.conflicts.is_empty() {
            details = details.child(section_note(
                "preset-conflicts",
                format!(
                    "暂时保留本机状态栏。请核对扩展和实例。\n{}",
                    preview.conflicts.join("\n")
                ),
            ));
        }
        let mut actions = view().flex_row().justify_end().gap_2().child(named_button(
            "取消",
            "preset-cancel",
            || false,
            move || editor.clear(),
        ));
        if r.before != next {
            actions = actions.child(named_button(
                "应用到草稿",
                "preset-apply",
                || false,
                move || editor.apply(),
            ));
        }
        view()
            .gap_3()
            .child(desktop_preview(signal(next)))
            .child(details)
            .child(actions)
            .into_element()
    }))
}

fn bindings(selection: Signal<PresetSelection>, r: &Review) -> impl IntoElement {
    const IDS: [&str; lattide_config::MAX_WIDGETS] = [
        "preset-binding-0",
        "preset-binding-1",
        "preset-binding-2",
        "preset-binding-3",
        "preset-binding-4",
        "preset-binding-5",
        "preset-binding-6",
        "preset-binding-7",
        "preset-binding-8",
        "preset-binding-9",
        "preset-binding-10",
        "preset-binding-11",
        "preset-binding-12",
        "preset-binding-13",
        "preset-binding-14",
        "preset-binding-15",
        "preset-binding-16",
        "preset-binding-17",
        "preset-binding-18",
        "preset-binding-19",
        "preset-binding-20",
        "preset-binding-21",
        "preset-binding-22",
        "preset-binding-23",
        "preset-binding-24",
        "preset-binding-25",
        "preset-binding-26",
        "preset-binding-27",
        "preset-binding-28",
        "preset-binding-29",
        "preset-binding-30",
        "preset-binding-31",
    ];
    let mut group =
        section("匹配本机实例").description("每个位置需要一个不同的同版实例。选择不会改变授权。");
    for (index, slot) in r.full.slots.iter().enumerate() {
        if !slot.needs_choice() || slot.candidates.is_empty() {
            continue;
        }
        let area = match slot.zone {
            Zone::Left => "左侧",
            Zone::Middle => "中间",
            Zone::Right => "右侧",
        };
        let label = format!("{area}第 {} 位 · {}", slot.position + 1, slot.package);
        let choices: Vec<_> = slot
            .candidates
            .iter()
            .filter_map(|&id| {
                let w = r.before.custom(id)?;
                let status = if w.script_enabled {
                    "已授权"
                } else {
                    "未授权"
                };
                let place = Zone::ALL
                    .into_iter()
                    .zip(["左侧", "中间", "右侧"])
                    .find_map(|(z, label)| {
                        r.before
                            .zone(z)
                            .iter()
                            .position(|item| *item == lattide_config::Widget::Custom(id))
                            .map(|i| format!("{label}第 {} 位", i + 1))
                    })
                    .unwrap_or_else(|| "未放置".into());
                Some((
                    id,
                    format!("{} · {}", w.name, id.as_str()),
                    format!("{place} · {status}"),
                ))
            })
            .collect();
        let details = choices
            .iter()
            .map(|(id, _, detail)| (*id, detail.clone()))
            .collect::<Vec<_>>();
        let picker = Choice::new(IDS[index], label.clone())
            .description(move |key| {
                details
                    .iter()
                    .find(|(id, _)| id.as_str() == key)
                    .map_or_else(
                        || "清除当前位置的选择".into(),
                        |(_, detail)| detail.clone().into(),
                    )
            })
            .full_width()
            .render(
                palette,
                move || {
                    selection.with(|s| {
                        let mut items = vec![SelectItem::new("", "请选择实例")];
                        items.extend(choices.iter().map(|(id, title, _)| {
                            let used = s.bindings.iter().any(|(slot, w)| *slot != index && w == id);
                            SelectItem::new(id.as_str().to_owned(), title.clone()).disabled(used)
                        }));
                        items
                    })
                },
                move || {
                    selection.with(|s| {
                        s.bindings
                            .get(&index)
                            .map(|id| id.as_str().to_string())
                            .unwrap_or_default()
                    })
                },
                move |value| {
                    selection.update(|s| {
                        if value.is_empty() {
                            s.bindings.remove(&index);
                        } else if let Ok(id) = WidgetId::parse(value)
                            && !s.bindings.values().any(|&w| w == id)
                        {
                            s.bindings.insert(index, id);
                        }
                    })
                },
            );
        group = group.child(
            view()
                .gap_2()
                .px_4()
                .py_3()
                .child(
                    text(label)
                        .text_size(scaled_text(14.))
                        .text_color(move || palette().text),
                )
                .child(picker),
        );
    }
    group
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

    #[component]
    fn MultipleInstances() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("multiple")
            .content(|| {
                let mut local = Config::parse(DEFAULT).unwrap();
                local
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
                let first = local.custom_widgets[0].id;
                let second = local.duplicate_custom(first).unwrap();
                local.custom_mut(second).unwrap().name = "听见".into();
                local.custom_mut(first).unwrap().script_enabled = true;
                let mut source = local.clone();
                source.gap = 14;
                source.set_theme(Theme::Ink);
                source.place_widget(lattide_config::Widget::Custom(first), Some(Zone::Left), 0);
                source.place_widget(
                    lattide_config::Widget::Custom(second),
                    Some(Zone::Middle),
                    0,
                );
                let src = DesktopPreset::export(&source).unwrap();
                let draft = signal(local.clone());
                let editor = Editor::new(draft, signal(local), signal(None));
                view()
                    .size_full()
                    .child(named_button(
                        "载入",
                        "test-load",
                        || false,
                        move || editor.load(&src).unwrap(),
                    ))
                    .child(text(move || {
                        draft.with(|c| {
                            format!(
                                "{} {} {} {}",
                                c.theme.id(),
                                c.gap,
                                c.widgets_left[0].key(),
                                c.widgets_middle[0].key()
                            )
                        })
                    }))
                    .child(page(editor))
            })
            .into_element()
    }

    #[test]
    fn choose_distinct_instances_and_keep_only_selected_parts() -> Result<(), String> {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<MultipleInstances>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(660.), px(1280.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:test-load")?;
        app.press("id:test-load")?;
        app.press("id:preset-gap")?;
        app.press("id:preset-theme")?;
        assert!(!app.shows("id:preset-apply"));
        app.press("id:preset-theme")?;
        app.press("id:preset-binding-0")?;
        app.press("id:preset-binding-0-option-2")?;
        app.press("id:preset-binding-1")?;
        assert!(!app.screen().enabled("id:preset-binding-1-option-2")?);
        app.press("id:preset-binding-1-option-1")?;
        assert!(!app.shows("id:preset-conflicts"));
        app.wait_for("text:听见 · now-playing_2")?;
        app.press("id:preset-bar")?;
        assert!(!app.shows("id:preset-binding-0"));
        app.press("id:preset-bar")?;
        app.press("id:preset-apply")?;
        app.wait_for("ink 10 custom.now-playing_2 custom.now-playing")?;
        app.press("id:preset-undo")?;
        app.wait_for("sea-salt 10 launcher title")?;
        Ok(())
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
