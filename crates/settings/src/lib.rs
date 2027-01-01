#![forbid(unsafe_code)]
mod packages;
mod pages;
pub mod popup;
mod preview;
mod rules;
mod services;
pub mod shell;
mod shortcuts;
pub mod studio;
mod window_page;
pub mod windows;
pub use shortcuts::overview;
mod ui;
use ::ui::{
    button::{ButtonVariant, button, button_fn},
    chrome,
    icon::icons,
    nav::{self, DesktopLabels, History},
    scale::{self, space},
    status::{self, BadgeTone},
};
use lattide_config::{Config, open};
use lattide_ext::{catalog::Package, installed::save_with_packages};
use nsh_core::prelude::*;
use std::path::PathBuf;
use ui::*;

// The switcher and settings share ownership of automatic groups.
fn merge_preferences(source: &str, disk: &str, next: &mut Config) -> Result<(), String> {
    let mut old = Config::parse(source)?;
    let fresh = Config::parse(disk)?;
    if old.window_groups != fresh.window_groups {
        if next.window_groups != old.window_groups && next.window_groups != fresh.window_groups {
            return Err("自动编组已在其他窗口更改，请重新加载后重试".into());
        }
        next.window_groups = fresh.window_groups.clone();
    }
    old.shortcuts = fresh.shortcuts.clone();
    old.window_groups = fresh.window_groups.clone();
    if old != fresh || old.edit(source)? != disk {
        return Err("文件已更改，请重新加载".into());
    }
    next.shortcuts = fresh.shortcuts;
    Ok(())
}

fn save_preferences(
    path: &std::path::Path,
    source: Signal<String>,
    draft: Signal<Config>,
    packages: &[Package],
) -> Result<String, String> {
    let disk = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut next = draft.get();
    if source.get() != disk {
        merge_preferences(&source.get(), &disk, &mut next)?;
    }
    let s = save_with_packages(path, &disk, &next, packages)?;
    draft.set(next);
    Ok(s)
}

#[derive(Clone, Copy)]
struct SettingsPath(Stored<PathBuf>);

pub fn editor(path: PathBuf) -> impl IntoElement {
    let input = open(&path);
    let initial = input
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|s| Config::parse(s));
    let source = signal(input.unwrap_or_default());
    let error = signal(initial.as_ref().err().cloned().unwrap_or_default());
    let draft = signal(initial.unwrap_or_else(|_| Config::parse(lattide_config::DEFAULT).unwrap()));
    let appearance = computed(move || draft.with(|c| (c.appearance(), c.interface.clone())));
    effect(move || {
        appearance.get();
        draft.with_untracked(|c| apply_interface(c, true));
    });
    // Reload also invalidates undo history when the disk snapshot did not change.
    let saved = signal_with(draft.get(), SignalEquals::Never);
    let undo_theme = signal(None);
    let presets = pages::presets::Editor::new(draft, saved, undo_theme);
    let status = signal(SharedString::from(""));
    let path = stored(path);
    provide_context(SettingsPath(path));
    let history = signal(History::with_details(pages::Page::Layout));
    provide_context(SettingsHistory(history));
    provide_context(Baseline(saved));
    // A separate Studio may save the same document. Do not discard an open
    // draft; the ordinary conflict check will protect that case on save.
    // A rule dialog holds a private copy until the user confirms. Keep
    // the underlying revision stable while either editor is open.
    let editing = signal(false);
    provide_context(EditorOpen(editing));

    let stamp = stored(None);
    set_interval(std::time::Duration::from_secs(1), move || {
        if editing.get_untracked() {
            return;
        }
        let Ok(meta) = path.with(|p| p.metadata()) else {
            return;
        };
        let key = Some((meta.modified().ok(), meta.len()));
        if stamp.get() == key || draft.with_untracked(|c| saved.with_untracked(|v| c != v)) {
            return;
        }
        stamp.replace(key);
        if let Ok(input) = path.with(|p| std::fs::read_to_string(p))
            && source.with_untracked(|s| s != &input)
            && let Ok(c) = Config::parse(&input)
        {
            source.set(input);
            draft.set(c.clone());
            saved.set(c);
            undo_theme.set(None);
            status.set("配置已同步".into());
        }
    });

    let quit_action = move || {
        if lattide_control::status().is_some()
            && let Err(e) = lattide_control::quit()
        {
            error.set(e);
            return;
        }
        nsh_core::element::desktop::current_window().close();
    };
    let open_keys = move || {
        if let Err(e) = std::env::current_exe()
            .and_then(|exe| std::process::Command::new(exe).arg("--shortcuts").spawn())
        {
            error.set(e.to_string())
        }
    };
    let dirty = move || draft.with(|c| saved.with(|v| c != v));
    let confirm = signal(None::<bool>);
    let failed = signal(false);
    // Undoing a preset discards its pending packages and their save error.
    let pending = computed(move || presets.has_pending());
    effect(move || {
        if !pending.get() && failed.get_untracked() {
            failed.set(false);
            error.set(String::new());
        }
    });
    let reload = move || match path
        .with(|p| open(p))
        .and_then(|s| Ok((Config::parse(&s)?, s)))
    {
        Ok((c, s)) => {
            source.set(s);
            draft.set(c.clone());
            saved.set(c);
            undo_theme.set(None);
            error.set(String::new());
            failed.set(false);
            status.set("已加载".into());
        }
        Err(e) => error.set(e),
    };
    let save_all = move || {
        if editing.get() || confirm.get().is_some() {
            return;
        }
        match path.with(|p| save_preferences(p, source, draft, &presets.pending())) {
            Ok(s) => {
                source.set(s);
                saved.set(draft.get());
                undo_theme.set(None);
                status.set("已保存".into());
                failed.set(false);
                error.set(String::new());
            }
            Err(e) => {
                failed.set(true);
                error.set(e);
            }
        }
    };
    on_key("mod+s", move |_| {
        if dirty() {
            save_all()
        }
    });
    let desktop = signal(pages::DesktopTab::Theme);
    let open_panels = move || {
        desktop.set(pages::DesktopTab::Panels);
        history.update(|h| h.visit(pages::Page::Desktop));
    };
    let footer = move || {
        let reload_ref = element_ref();
        let actions = view()
            .flex_row()
            .items_center()
            .gap(px(space::SM))
            .child(
                button(palette, "重新加载")
                    .test_id("settings-reload")
                    .focus_ref(reload_ref)
                    .on_press(move || {
                        if dirty() {
                            confirm.set(Some(false))
                        } else {
                            reload()
                        }
                    }),
            )
            .child(
                button_fn(palette, move || {
                    if failed.get() {
                        "重试保存"
                    } else {
                        "保存"
                    }
                    .into()
                })
                .test_id("settings-save")
                .variant(ButtonVariant::Primary)
                .on_press(save_all),
            );
        let message = move || -> SharedString {
            if !error.with(String::is_empty) {
                return error.get().into();
            }
            if dirty() {
                return "有未保存的修改".into();
            }
            if !status.get().is_empty() {
                return status.get();
            }
            "保存后应用到桌面".into()
        };
        let tone = move || {
            if !error.with(String::is_empty) {
                BadgeTone::Danger
            } else if dirty() {
                BadgeTone::Info
            } else {
                BadgeTone::Neutral
            }
        };
        chrome::page_column()
            .flex_shrink_0()
            .py(scale::gap)
            .child(status::action_bar(palette, message, tone, view(), actions))
            .child(when(
                move || confirm.get().is_some(),
                move || {
                    track_dialog();
                    let quit = confirm.get_untracked() == Some(true);
                    let cancel = move || {
                        confirm.set(None);
                        if !quit {
                            reload_ref.focus()
                        }
                    };
                    chrome::danger_dialog(
                        palette,
                        chrome::Confirmation {
                            id: if quit {
                                "settings-exit"
                            } else {
                                "settings-discard"
                            },
                            title: if quit {
                                "退出 Lattide？"
                            } else {
                                "放弃未保存的修改？"
                            }
                            .into(),
                            consequence: if quit {
                                "窗口管理将停止，未保存的设置将丢失。"
                            } else {
                                "重新加载会用磁盘配置替换所有页面的草稿，此操作无法撤销。"
                            }
                            .into(),
                            cancel: "继续编辑".into(),
                            confirm: if quit {
                                "退出 Lattide"
                            } else {
                                "放弃并加载"
                            }
                            .into(),
                        },
                        cancel,
                        move || {
                            cancel();
                            if quit { quit_action() } else { reload() }
                        },
                    )
                },
            ))
    };
    nav::desktop(
        palette,
        "Lattide",
        DesktopLabels::ZH_CN,
        pages::DESTINATIONS,
        history,
        move |page| {
            (history.with(|h| h.current() != page)
                && draft.with(|a| saved.with(|b| page.changed(a, b))))
            .then_some("未保存")
        },
        move |page| {
            let body = match page {
                pages::Page::Layout => window_page::layout_page(draft).into_element(),
                pages::Page::Windows => window_page::effects_page(draft).into_element(),
                pages::Page::Rules => rules::page(draft).into_element(),
                pages::Page::Desktop => {
                    pages::desktop(draft, saved, undo_theme, desktop, presets).into_element()
                }
                pages::Page::Bar => pages::bar(draft, open_panels).into_element(),
            };
            chrome::page_frame(palette)
                .child(body)
                .child(when(move || history.with(|h| h.current() == page), footer))
                .into_element()
        },
    )
    .command("nav-shortcuts", "快捷键", icons::COMMAND, open_keys)
    .command("settings-quit", "退出 Lattide", icons::X, move || {
        // Let the compact menu restore focus to its trigger before the dialog opens.
        nsh_core::element::request_animation_frame(move |_| confirm.set(Some(true)));
    })
}

#[derive(Clone, Copy)]
struct SettingsHistory(Signal<History<pages::Page, lattide_config::WidgetId>>);

impl SettingsHistory {
    fn edit_widget(self, id: lattide_config::WidgetId) {
        self.0.update(|h| {
            // Switching instances replaces the open editor, keeping its entry point.
            if h.detail().is_some() {
                h.back();
            }
            h.visit_detail(id, "编辑组件");
        });
    }
}

#[derive(Clone, Copy)]
struct Baseline(Signal<Config>);

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::Backdrop;
    use std::{sync::OnceLock, time::Duration};
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    #[component]
    fn Harness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("main")
            .content(|| editor(PATH.get().unwrap().clone()))
            .into_element()
    }
    #[component]
    fn NavigationHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("navigation")
            .content(|| {
                let dir = stored(tempfile::tempdir().unwrap());
                let path = dir.with(|d| d.path().join("settings.toml"));
                editor(path)
            })
            .into_element()
    }

    #[test]
    fn shared_group_saves_merge_only_independent_changes() {
        let base = lattide_config::DEFAULT;
        let mut own = Config::parse(base).unwrap();
        let group = |name: &str| lattide_config::WindowGroup {
            name: name.into(),
            apps: vec!["a.exe".into(), "b.exe".into()],
            tabbed: true,
        };
        let mut other = own.clone();
        own.gap = 17;
        other.window_groups.push(group("外部"));
        let disk = other.edit(base).unwrap();
        let mut conflict = own.clone();
        conflict.window_groups.push(group("本地"));
        assert!(
            merge_preferences(base, &disk, &mut conflict)
                .unwrap_err()
                .contains("自动编组")
        );
        merge_preferences(base, &disk, &mut own).unwrap();
        assert_eq!(own.gap, 17);
        assert_eq!(own.window_groups, other.window_groups);
        let mut keys = Config::parse(base).unwrap();
        keys.shortcuts
            .insert("focus_left".into(), "Ctrl+Shift+F9".into());
        merge_preferences(base, &keys.edit(base).unwrap(), &mut conflict).unwrap();
        assert_eq!(conflict.window_groups, [group("本地")]);
        assert_eq!(conflict.shortcuts, keys.shortcuts);
    }

    #[test]
    fn card_notes_and_previews_follow_the_settings_hierarchy() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<NavigationHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(840.), px(860.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let above = |app: &nsh_testing::Headless, first: &str, second: &str| {
            let bounds = |selector| app.screen().layout(selector).unwrap().unwrap().bounds;
            let top = bounds(first);
            assert!(
                top.origin.y.0 + top.size.height.0 <= bounds(second).origin.y.0,
                "{first} should be above {second}"
            );
        };
        app.wait_for("id:nav-rules").unwrap();
        app.press("id:nav-rules").unwrap();
        app.press("id:rule-edit-0").unwrap();
        above(&app, "继承全局效果", "id:exe");
        app.press_key("escape").unwrap();
        app.press("id:rule-edit-1").unwrap();
        above(&app, "继承分组 · 终端", "id:exe");
        app.press("id:rule-cancel").unwrap();
        app.press("id:rules-groups").unwrap();
        assert!(!app.shows("继承分组 · 终端"));

        let divided_note = |app: &nsh_testing::Headless, row: &str, note: &str| {
            above(app, row, note);
            let style = app.screen().view_style(note).unwrap().unwrap();
            assert_eq!(style.border_widths[0], px(1.));
        };
        app.press("id:nav-bar").unwrap();
        app.press("id:bar-permissions").unwrap();
        divided_note(&app, "id:custom-external", "id:permissions-empty");
        app.press("id:nav-desktop").unwrap();
        divided_note(&app, "id:theme-background", "id:theme-border-status");
        app.press("id:theme-preset").unwrap();
        app.press("id:theme-preset-option-1").unwrap();
        app.wait_for("海盐蓝 → 石墨紫").unwrap();
        app.press("id:theme-undo").unwrap();
        app.wait_for("海盐蓝 · 与已保存的主题一致").unwrap();
        app.press("id:theme-preset").unwrap();
        app.press("id:theme-preset-option-1").unwrap();
        app.press("id:theme-restore").unwrap();
        app.wait_for("海盐蓝 · 与已保存的主题一致").unwrap();
        app.press("id:desktop-launcher").unwrap();
        above(&app, "id:sample-terminal", "点击示例只预览选中效果。");
        above(&app, "点击示例只预览选中效果。", "id:launcher-icons");
    }

    #[test]
    fn navigation_fits_both_shells_and_keeps_the_draft() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<NavigationHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(440.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:nav.menu").unwrap();
        app.press("id:page-columns").unwrap();
        for width in [390., 530., 736., 1050.] {
            app.set_viewport(Size::new(px(width), px(440.))).unwrap();
            for (page, tabs) in [
                (
                    "nav-layout",
                    &[
                        "layout-tiling",
                        "layout-widths",
                        "layout-workspaces",
                        "layout-tabs",
                    ][..],
                ),
                (
                    "nav-windows",
                    &["window-material", "window-frame", "window-animation"][..],
                ),
                (
                    "nav-rules",
                    &["rules-apps", "rules-groups", "rules-auto"][..],
                ),
                (
                    "nav-bar",
                    &[
                        "bar-layout",
                        "bar-library",
                        "bar-appearance",
                        "bar-permissions",
                    ][..],
                ),
                (
                    "nav-desktop",
                    &[
                        "desktop-theme",
                        "desktop-panels",
                        "desktop-launcher",
                        "desktop-presets",
                    ][..],
                ),
            ] {
                let link = if width < 688. {
                    app.press("id:nav.menu").unwrap();
                    app.press(&format!("id:menu.{page}")).unwrap();
                    "nav.menu"
                } else {
                    app.press(&format!("id:{page}")).unwrap();
                    page
                };
                for id in [link, "settings-save", "settings-reload"]
                    .into_iter()
                    .chain(
                        (width >= 688.)
                            .then_some(["nav-shortcuts", "settings-quit"])
                            .into_iter()
                            .flatten(),
                    )
                    .chain(tabs.iter().copied())
                {
                    let selector = format!("id:{id}");
                    assert_eq!(app.screen().count(&selector).unwrap(), 1, "{id}");
                    let b = app.screen().layout(&selector).unwrap().unwrap().bounds;
                    assert!(
                        b.origin.x.0 >= 0.
                            && b.origin.x.0 + b.size.width.0 <= width + 0.1
                            && b.origin.y.0 >= 0.
                            && b.origin.y.0 + b.size.height.0 <= 440.1
                            && b.size.width.0 > 0.,
                        "{width} {id} {b:?}"
                    );
                }
                for tab in tabs {
                    app.press(&format!("id:{tab}")).unwrap();
                }
            }
            app.wait_for("有未保存的修改").unwrap();
        }
        app.set_viewport(Size::new(px(840.), px(860.))).unwrap();
        for id in [
            "nav-bar",
            "bar-layout",
            "bar-clock",
            "widget-panels",
            "panel-wide",
            "desktop-theme",
            "desktop-motion",
            "nav-windows",
            "window-animation",
        ] {
            app.press(&format!("id:{id}")).unwrap();
        }
        app.wait_for("窗口动效已关闭，已设置的时长会保留").unwrap();
        app.press("id:settings-reload").unwrap();
        app.wait_for("id:settings-discard >> id:confirm").unwrap();
        app.press("id:settings-discard >> id:confirm").unwrap();
        app.wait_for("已加载").unwrap();
        app.wait_for_gone("窗口动效已关闭，已设置的时长会保留", Duration::from_secs(2))
            .unwrap();
    }

    fn desktop_harness() -> nsh_testing::Headless {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<NavigationHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(1024.), px(820.));
        nsh_testing::Headless::start(cfg).unwrap()
    }

    #[test]
    fn exit_cancel_returns_to_the_visible_navigation_control() -> Result<(), String> {
        for narrow in [false, true] {
            let mut app = desktop_harness();
            app.first_render()?;
            if narrow {
                app.set_viewport(Size::new(px(390.), px(760.)))?;
                app.wait_for("id:nav.menu")?;
                app.press_key("tab")?;
                app.press_key("up")?;
                app.wait_for("id:menu.nav-shortcuts")?;
                app.press_key("enter")?;
            } else {
                app.wait_for("id:settings-quit")?;
                // Tab onto the command. A pointer press doesn't give it keyboard focus.
                // Sidebar toggle, caption buttons, destinations, then the two commands.
                for _ in 0..(1 + 3 + pages::DESTINATIONS.len() + 2) {
                    app.press_key("tab")?;
                }
                app.press_key("enter")?;
            }
            app.wait_for_within("id:settings-exit >> id:cancel", Duration::from_secs(1))?;
            assert_eq!(
                app.screen()
                    .accessibility(Some("id:settings-exit"))?
                    .unwrap()
                    .role,
                Some(AccessibilityRole::AlertDialog)
            );
            app.press_key("escape")?;
            app.wait_for_gone("id:settings-exit", Duration::from_secs(1))?;
            app.press_key("enter")?;
            if narrow {
                app.wait_for_within("id:menu.settings-quit", Duration::from_secs(1))?;
            } else {
                app.wait_for_within("id:settings-exit >> id:cancel", Duration::from_secs(1))?;
                app.press("id:settings-exit >> id:cancel")?;
            }
        }
        Ok(())
    }

    #[test]
    fn workspace_validation_history_and_undo_are_draft_only() -> Result<(), String> {
        let mut app = desktop_harness();
        app.wait_for("id:nav-bar")?;
        app.press("id:nav-bar")?;
        app.press("id:bar-library")?;
        app.type_text("id:library-search", "CPU")?;
        app.press("id:nav-layout")?;
        app.press("id:layout-workspaces")?;
        app.press("id:workspace-custom")?;
        app.press("id:workspace-show-all")?;
        app.press("id:workspace-edit-0")?;
        app.wait_for("id:workspace-name")?;
        assert!(!app.screen().enabled("id:workspace-confirm")?);
        app.type_text("id:workspace-name", &"字".repeat(25))?;
        assert!(!app.screen().enabled("id:workspace-confirm")?);
        app.press_key("alt+left")?;
        app.press_key("escape")?;
        app.wait_for("id:workspace-edit-0")?;
        app.press_key("enter")?;
        app.wait_for("id:workspace-name")?;
        app.type_text("id:workspace-name", "开发")?;
        app.press("id:workspace-confirm")?;
        app.press_key("alt+left")?;
        app.wait_for("id:library-cpu")?;
        assert!(!app.shows("id:library-clock"));
        app.press("id:nav.forward")?;
        app.wait_for("id:workspace-undo")?;
        app.press("id:workspace-undo")?;
        app.wait_for("保存后应用到桌面")?;
        app.press("id:workspace-edit-1")?;
        app.type_text("id:workspace-name", "撤销测试")?;
        app.press("id:workspace-confirm")?;
        app.press("id:settings-reload")?;
        app.wait_for("id:settings-discard >> id:cancel")?;
        app.press_key("enter")?;
        app.wait_for("id:workspace-undo")?;
        app.press("id:settings-reload")?;
        app.wait_for("id:settings-discard >> id:confirm")?;
        app.press("id:settings-discard >> id:confirm")?;
        app.wait_for("已加载")?;
        assert!(!app.shows("id:workspace-undo"));
        Ok(())
    }

    #[test]
    fn interface_preferences_survive_save_and_drive_narrow_reflow() -> Result<(), String> {
        let mut app = desktop_harness();
        app.wait_for("id:nav-desktop")?;
        app.press("id:nav-desktop")?;
        for label in ["海盐蓝", "柔和", "紧凑", "100%"] {
            app.wait_for(label)?;
        }
        for (control, i) in [
            ("theme-preset", 3),
            ("interface-style", 2),
            ("interface-density", 1),
            ("interface-text", 2),
        ] {
            app.press(&format!("id:{control}"))?;
            app.press(&format!("id:{control}-option-{i}"))?;
        }
        app.press_key("ctrl+s")?;
        app.wait_for("已保存")?;
        app.press("id:settings-reload")?;
        app.wait_for("已加载")?;
        for label in ["亚麻纸", "极简", "标准", "125%"] {
            app.wait_for(label)?;
        }
        app.set_viewport(Size::new(px(390.), px(760.)))?;
        app.press("id:nav.menu")?;
        app.press("id:menu.nav-rules")?;
        app.press("id:rule-edit-1")?;
        app.wait_for("id:exe")?;
        let field = app.screen().layout("id:exe")?.unwrap().bounds;
        assert!(field.size.width.0 > 260. && field.origin.x.0 + field.size.width.0 <= 390.);
        Ok(())
    }

    #[test]
    fn settings_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.toml");
        PATH.set(path.clone()).unwrap();
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(900.), px(1100.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:nav-windows", wait).unwrap();
        app.press("id:nav-windows").unwrap();
        app.hover("id:material-active-mica").unwrap();
        app.press("id:material-active-mica").unwrap();
        app.wait_for_within("云母 · 96%", wait).unwrap();
        app.wait_for_within("有未保存的修改", wait).unwrap();
        app.press("id:nav-layout").unwrap();
        app.press("id:page-columns").unwrap();
        app.press("id:nav-bar").unwrap();
        app.press("id:bar-media").unwrap();
        app.press("id:widget-hide").unwrap();
        app.press("id:widget-done").unwrap();
        app.press("id:bar-appearance").unwrap();
        app.press("id:key-echo").unwrap();
        app.press("id:bar-floating").unwrap();
        app.press("id:bar").unwrap();
        app.press("id:nav-desktop").unwrap();
        app.press("id:desktop-launcher").unwrap();
        app.press("id:launcher-icons").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(c.effects.material(true), Backdrop::Mica);
        assert!(!c.bar && c.bar_floating && c.launcher_icons);
        assert!(c.page_columns && !c.key_echo && !c.bar_media);
        app.press("id:nav-windows").unwrap();
        app.press("id:window-frame").unwrap();
        std::fs::write(&path, lattide_config::DEFAULT).unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("文件已更改，请重新加载", wait).unwrap();
        app.press("id:settings-reload").unwrap();

        app.wait_for_within("已加载", wait).unwrap();
        app.wait_for_within("圆角 8 px · 材质示意", wait).unwrap();
        app.press("id:caption-compat").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(
            Config::parse(&open(&path).unwrap())
                .unwrap()
                .effects
                .caption_compat,
            lattide_config::CaptionCompat::Off
        );
        app.press("id:caption-compat").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(
            Config::parse(&open(&path).unwrap())
                .unwrap()
                .effects
                .caption_compat,
            lattide_config::CaptionCompat::Auto
        );
        app.wait_for_within("圆角 8 px · 材质示意", wait).unwrap();
        app.press("id:nav-rules").unwrap();
        app.wait_for_within("id:rule-edit-1", wait).unwrap();
        app.press("id:rule-edit-1").unwrap();
        app.press("id:rule-floating").unwrap();
        assert!(!app.shows("id:rule-workspace-enabled"));
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:rule-dialog", wait).unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("id:rule-workspace-enabled").unwrap();
        app.press("id:rule-effects").unwrap();
        app.press("id:material-active-off").unwrap();
        app.press("id:caption-compat-on").unwrap();
        app.press("id:rule-confirm").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(
            c.resolve("WindowsTerminal.exe").1.material(true),
            Backdrop::Off
        );
        assert_eq!(
            c.resolve("WindowsTerminal.exe").1.caption_compat,
            lattide_config::CaptionCompat::Force
        );
        assert_eq!(
            c.effects.caption_compat,
            lattide_config::CaptionCompat::Auto
        );
        assert_eq!(
            c.resolve("chrome.exe").1.caption_compat,
            lattide_config::CaptionCompat::Auto
        );
        assert_eq!(c.effects.backdrop, Backdrop::Acrylic);
        app.press("id:rule-add").unwrap();
        app.press("id:rule-confirm").unwrap();
        app.wait_for("id:rule-error").unwrap();
        app.press_key("escape").unwrap();
        app.wait_for_gone("id:rule-dialog", wait).unwrap();
        assert!(!app.shows("id:rule-edit-2"));
        app.press_key("enter").unwrap();
        app.wait_for("id:exe").unwrap();
        app.type_text("id:exe", "new.exe").unwrap();
        app.press("id:rule-confirm").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(
            Config::parse(&open(&path).unwrap()).unwrap().rules[2].exe,
            "new.exe"
        );
        app.press("id:rule-remove-2").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(Config::parse(&open(&path).unwrap()).unwrap().rules.len(), 2);
        app.press("id:rules-groups").unwrap();
        app.press("id:group-add").unwrap();
        app.type_text("id:group-name", "Test").unwrap();
        app.type_text("id:apps", "test.exe, foo.exe").unwrap();
        app.press("id:rule-effects").unwrap();
        app.press("id:material-inactive-mica").unwrap();
        app.press("id:rule-confirm").unwrap();
        app.press("id:settings-save").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(c.resolve("FOO.exe").1.material(false), Backdrop::Mica);
        app.press("id:group-edit-4").unwrap();
        app.press("id:rule-effects").unwrap();
        app.press("id:rule-reset").unwrap();
        app.press("id:rule-cancel").unwrap();
        app.press("id:settings-save").unwrap();
        assert_eq!(Config::parse(&open(&path).unwrap()).unwrap(), c);
        for i in (0..5).rev() {
            app.press(&format!("id:group-remove-{i}")).unwrap();
        }
        app.wait_for("id:rules-empty").unwrap();
        app.press("id:group-presets").unwrap();
        app.wait_for("id:group-edit-3").unwrap();
        assert!(!app.shows("id:group-edit-4"));
        assert_eq!(Config::parse(&open(&path).unwrap()).unwrap(), c);
        assert_eq!(c.resolve("test.exe").1.material(true), Backdrop::Acrylic);
        app.press("id:rules-auto").unwrap();
        app.press("id:auto-add").unwrap();
        app.type_text("id:auto-name", "编码").unwrap();
        app.press("id:group-stack").unwrap();
        for exe in ["code.exe", "wt.exe"] {
            app.type_text("id:auto-exe", exe).unwrap();
            app.press("id:auto-append").unwrap();
        }
        app.press("id:member-up-1").unwrap();
        app.press("id:auto-confirm").unwrap();
        app.wait_for("wt.exe → code.exe").unwrap();
        assert!(
            Config::parse(&open(&path).unwrap())
                .unwrap()
                .window_groups
                .is_empty()
        );
        app.press("id:auto-edit-0").unwrap();
        app.press("id:member-first").unwrap();
        app.press("id:auto-confirm").unwrap();
        app.wait_for("请至少选择两个不同的程序").unwrap();
        app.press_key("escape").unwrap();
        app.press("id:settings-save").unwrap();
        let groups = Config::parse(&open(&path).unwrap()).unwrap().window_groups;
        assert_eq!(groups[0].apps, ["wt.exe", "code.exe"]);
        assert!(!groups[0].tabbed);
        app.press("id:auto-remove-0").unwrap();
        assert!(!app.shows("id:auto-edit-0"));
        app.set_viewport(Size::new(px(530.), px(440.))).unwrap();
        app.press("id:settings-reload").unwrap();
        app.wait_for("id:settings-discard >> id:confirm").unwrap();
        app.press("id:settings-discard >> id:confirm").unwrap();
        app.wait_for_within("已加载", wait).unwrap();
        app.press_key("tab").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
    }
}
