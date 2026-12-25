#![forbid(unsafe_code)]
mod pages;
mod preview;
mod rules;
pub mod shell;
mod shortcuts;
mod window_page;
pub mod windows;
pub use shortcuts::overview;
mod ui;
use ::ui::{
    scaled_text,
    status::{StatusTone, status_dot},
};
use lattide_config::{Config, open, save};
use nsh_core::prelude::*;
use std::path::PathBuf;
use ui::*;

// The shortcuts window is independent. Merge only its changes into an
// unsaved settings draft and continue to reject other concurrent edits.
fn save_preferences(
    path: &std::path::Path,
    source: Signal<String>,
    draft: Signal<Config>,
) -> Result<String, String> {
    let disk = open(path)?;
    let mut next = draft.get();
    for g in &mut next.groups {
        g.apps = g
            .apps
            .iter()
            .map(|a| a.trim())
            .filter(|a| !a.is_empty())
            .map(String::from)
            .collect();
    }
    if source.get() != disk {
        let mut old = Config::parse(&source.get())?;
        let fresh = Config::parse(&disk)?;
        old.shortcuts = fresh.shortcuts.clone();
        if old != fresh || old.edit(&source.get())? != disk {
            return Err("文件已更改，请重新加载".into());
        }
        next.shortcuts = fresh.shortcuts;
    }
    let s = save(path, &disk, &next)?;
    draft.set(next);
    Ok(s)
}

pub fn editor(path: PathBuf) -> impl IntoElement {
    let input = open(&path);
    let initial = input
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|s| Config::parse(s));
    let source = signal(input.unwrap_or_default());
    let index = signal(rules::Scope::Global);
    let error = signal(initial.as_ref().err().cloned().unwrap_or_default());
    let draft = signal(initial.unwrap_or_else(|_| Config::parse(lattide_config::DEFAULT).unwrap()));
    effect(move || set_theme(draft.with(|c| c.theme)));
    let saved = signal(draft.get());
    let status = signal(SharedString::from(""));
    let path = std::rc::Rc::new(path);
    let reload = path.clone();
    let save_path = path.clone();
    let running = signal(lattide_control::status().is_some());
    set_interval(std::time::Duration::from_secs(1), move || {
        running.set(lattide_control::status().is_some())
    });
    let compact = || window().width.0 < 700.;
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
    let actions = view()
        .flex_row()
        .items_center()
        .gap_2p5()
        .child(button(
            "重新加载",
            || false,
            move || match open(&reload).and_then(|s| Ok((Config::parse(&s)?, s))) {
                Ok((c, s)) => {
                    index.set(rules::Scope::Global);
                    source.set(s);
                    draft.set(c.clone());
                    saved.set(c);
                    error.set(String::new());
                    status.set("已加载".into());
                }
                Err(e) => error.set(e),
            },
        ))
        .child(button(
            "保存",
            || true,
            move || match save_preferences(&save_path, source, draft) {
                Ok(s) => {
                    source.set(s);
                    saved.set(draft.get());
                    status.set("已保存".into());
                    error.set(String::new());
                }
                Err(e) => error.set(e),
            },
        ));
    let status_line = text(move || -> SharedString {
        if !error.get().is_empty() {
            return error.get().into();
        }
        if draft.get() != saved.get() {
            return "有未保存的修改".into();
        }
        if !status.get().is_empty() {
            return status.get();
        }
        if compact() {
            format!(
                "{} 条应用规则 · {}",
                draft.with(|c| c.rules.len()),
                if running.get() {
                    "管理器运行中"
                } else {
                    "管理器未运行"
                }
            )
            .into()
        } else {
            format!("{} 条应用规则", draft.with(|c| c.rules.len())).into()
        }
    })
    .text_color(move || {
        let p = palette();
        if error.get().is_empty() {
            p.muted
        } else {
            p.error
        }
    })
    .text_size(scaled_text(13.5));

    let page = signal(pages::Page::Windows);

    let sidebar_footer = move || {
        view()
            .gap_3()
            .pt_3()
            .border_t_1()
            .border_color(move || palette().hairline)
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .child(status_dot(
                        move || {
                            if running.get() {
                                StatusTone::Live
                            } else {
                                StatusTone::Idle
                            }
                        },
                        palette,
                        reduce_motion,
                    ))
                    .child(
                        text(move || {
                            if running.get() {
                                "管理器运行中"
                            } else {
                                "管理器未运行"
                            }
                        })
                        .text_size(scaled_text(13.5))
                        .text_color(move || palette().muted),
                    ),
            )
            .child(danger_button("退出 Lattide", quit_action))
    };

    let footer = view()
        .flex_shrink_0()
        .border_t_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().background)
        .px_6()
        .py_3p5()
        .flex_row()
        .items_center()
        .gap_3()
        .child(when(compact, move || {
            danger_button("退出 Lattide", quit_action)
        }))
        .child(view().flex_1().min_w_0().child(status_line))
        .child(actions);

    let body = view()
        .flex_1()
        .min_h_0()
        .style_when(move || !compact(), |s| s.flex_row())
        .child(when(
            move || !compact(),
            move || pages::sidebar(page, open_keys, sidebar_footer()),
        ))
        .child(when(compact, move || pages::navigation(page, open_keys)))
        .child(
            view()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(dynamic(move || match page.get() {
                    pages::Page::Windows => window_page::page(draft, index).into_element(),
                    pages::Page::Bar => pages::bar(draft).into_element(),
                    pages::Page::Launcher => pages::launcher(draft).into_element(),
                }))
                .child(footer),
        );

    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("桌面设置"))
        .child(body)
}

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
    #[test]
    fn settings_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.toml");
        PATH.set(path.clone()).unwrap();
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(620.), px(1100.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = Duration::from_secs(3);
        app.wait_for_within("id:聚焦云母", wait).unwrap();
        app.hover("id:聚焦云母").unwrap();
        app.press("id:聚焦云母").unwrap();
        app.wait_for_within("云母 · 96%", wait).unwrap();
        app.wait_for_within("有未保存的修改", wait).unwrap();
        app.press("id:page-columns").unwrap();
        app.press("id:状态栏").unwrap();
        app.press("id:key-echo").unwrap();
        app.press("id:bar-media").unwrap();
        app.press("id:悬浮圆角").unwrap();
        app.press("id:bar").unwrap();
        app.press("id:启动器").unwrap();
        app.press("id:launcher-icons").unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(c.effects.material(true), Backdrop::Mica);
        assert!(!c.bar && c.bar_floating && c.launcher_icons);
        assert!(c.page_columns && !c.key_echo && !c.bar_media);
        app.press("id:窗口").unwrap();
        std::fs::write(&path, lattide_config::DEFAULT).unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("文件已更改，请重新加载", wait).unwrap();
        app.press("id:重新加载").unwrap();
        app.wait_for_within("已加载", wait).unwrap();
        app.press("id:应用规则").unwrap();
        app.wait_for_within("id:下一条", wait).unwrap();
        app.press("id:下一条").unwrap();
        app.press("id:聚焦关闭").unwrap();
        app.press("id:caption-compat").unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(
            c.resolve("WindowsTerminal.exe").1.material(true),
            Backdrop::Off
        );
        assert!(c.resolve("WindowsTerminal.exe").1.caption_compat);
        assert!(!c.effects.caption_compat);
        assert_eq!(c.effects.backdrop, Backdrop::Acrylic);
        app.press("id:新增规则").unwrap();
        app.type_text("id:exe", "new.exe").unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(
            Config::parse(&open(&path).unwrap()).unwrap().rules[2].exe,
            "new.exe"
        );
        app.press("id:删除").unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        assert_eq!(Config::parse(&open(&path).unwrap()).unwrap().rules.len(), 2);
        app.press("id:应用分组").unwrap();
        app.press("id:新增分组").unwrap();
        app.type_text("id:group-name", "Test").unwrap();
        app.type_text("id:apps", "test.exe, foo.exe").unwrap();
        app.press("id:失焦云母").unwrap();
        app.press("id:保存").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
        let c = Config::parse(&open(&path).unwrap()).unwrap();
        assert_eq!(c.resolve("FOO.exe").1.material(false), Backdrop::Mica);
        assert_eq!(c.resolve("test.exe").1.material(true), Backdrop::Acrylic);
        app.set_viewport(Size::new(px(530.), px(440.))).unwrap();
        app.press("id:重新加载").unwrap();
        app.wait_for_within("已加载", wait).unwrap();
        app.press_key("shift+tab").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for_within("已保存", wait).unwrap();
    }
}
