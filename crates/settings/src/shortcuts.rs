use crate::ui::*;
use ::ui::scaled_text;
use lattide_config::{
    Config, open, save,
    shortcuts::{Binding, Chord, catalog, resolve},
};
use lattide_control::{Active, status};
use nsh_core::prelude::*;
use std::{path::PathBuf, time::Duration};

#[derive(Clone, Copy)]
struct Model {
    list: Signal<Vec<Binding>>,
    active: Signal<Option<Active>>,
    selected: Signal<usize>,
    input: Signal<String>,
    error: Signal<String>,
    note: Signal<String>,
}
impl Model {
    fn select(self, i: usize) {
        self.selected.set(i);
        self.input
            .set(self.list.with(|list| list[i].requested.label()));
        self.error.set(String::new());
        self.note.set(String::new());
    }
    fn actual(self, i: usize) -> Option<Chord> {
        self.list.with(|list| {
            self.active.with(|active| match active {
                Some(keys) => keys.get(&list[i].id).copied(),
                None => Some(list[i].requested),
            })
        })
    }
    fn apply(self, path: &std::path::Path, reset: bool) -> Result<(), String> {
        let text = open(path)?;
        let mut c = Config::parse(&text)?;
        let i = self.selected.get();
        let old = self.list.with(|list| list[i].clone());
        if resolve(&c.shortcuts)?[i] != old {
            return Err("该快捷键已在别处修改，请重新打开总览".into());
        }
        if reset {
            c.shortcuts.remove(&old.name);
        } else {
            let chord = Chord::parse(&self.input.get())?;
            if chord == old.default {
                c.shortcuts.remove(&old.name);
            } else {
                c.shortcuts.insert(old.name.clone(), chord.label());
            }
        }
        let list = resolve(&c.shortcuts)?;
        let requested = list[i].requested;
        if requested != old.default
            && self.actual(i) != Some(requested)
            && !lattide_control::available(requested)
        {
            return Err(format!("{} 已被占用，请换一个组合", requested.label()));
        }
        save(path, &text, &c)?;
        self.list.set(list);
        self.select(i);
        self.note.set("已保存".into());
        Ok(())
    }
    fn row(self, i: usize) -> impl IntoElement {
        let entry = self.list.with(|list| list[i].clone());
        ::ui::keycap::shortcut_row(
            palette,
            entry.title,
            move || self.selected.get() == i,
            move || self.actual(i).map(Chord::parts),
            "未注册",
        )
        .test_id(entry.name)
        .on_press(move || self.select(i))
    }
    fn group(self, label: &'static str, range: std::ops::Range<usize>) -> impl IntoElement {
        section(label).child(
            view()
                .px_2p5()
                .pb_2p5()
                .gap_0p5()
                .children(range.map(|i| self.row(i))),
        )
    }
}
pub fn overview(path: PathBuf) -> impl IntoElement {
    load_theme();
    let start = open(&path)
        .and_then(|s| Config::parse(&s))
        .and_then(|c| resolve(&c.shortcuts));
    let error = signal(start.as_ref().err().cloned().unwrap_or_default());
    let list = signal(start.unwrap_or_else(|_| catalog()));
    let m = Model {
        list,
        active: signal(status()),
        selected: signal(0),
        input: signal(list.with(|v| v[0].requested.label())),
        error,
        note: signal(String::new()),
    };
    let win = nsh_core::element::desktop::current_window();
    on_key("escape", move |_| win.close());
    set_interval(Duration::from_millis(500), move || m.active.set(status()));
    let action = move |reset| {
        let path = path.clone();
        move || {
            if let Err(e) = m.apply(&path, reset) {
                error.set(e)
            }
        }
    };
    let editor = view()
        .flex_shrink_0()
        .border_t_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().background)
        .px_6()
        .py_4()
        .gap_2p5()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text(move || list.with(|v| v[m.selected.get()].title.clone()))
                        .text_color(move || palette().text)
                        .text_size(scaled_text(15.5))
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(view().flex_1())
                .child(field(
                    "shortcut",
                    "组合键",
                    move || m.input.get(),
                    move |v| {
                        m.input.set(v.into());
                        error.set(String::new());
                        m.note.set(String::new())
                    },
                ))
                .child(named_button(
                    "恢复默认",
                    "shortcut-reset",
                    || false,
                    action(true),
                ))
                .child(named_button(
                    "保存快捷键",
                    "shortcut-save",
                    || true,
                    action(false),
                )),
        )
        .child(
            text(move || {
                if !error.get().is_empty() {
                    return error.get();
                }
                let i = m.selected.get();
                let requested = list.with(|v| v[i].requested);
                if m.active.with(Option::is_some) && m.actual(i) != Some(requested) {
                    return format!(
                        "配置为 {}，当前生效为 {}",
                        requested.label(),
                        m.actual(i).map_or("未注册".into(), Chord::label)
                    );
                }
                if !m.note.get().is_empty() {
                    return m.note.get();
                }
                let source = if m.active.with(Option::is_some) {
                    "当前生效"
                } else {
                    "管理器未运行，显示配置值"
                };
                format!("{source}  ·  选择操作后输入组合键，如 Ctrl+Alt+H，Esc 关闭")
            })
            .text_size(scaled_text(13.5))
            .text_color(move || {
                let p = palette();
                if error.get().is_empty() {
                    p.muted
                } else {
                    p.error
                }
            }),
        );
    view()
        .size_full()
        .bg(move || palette().background)
        .child(title_bar("快捷键总览"))
        .child(
            scroll().flex_1().min_h_0().child(
                view()
                    .flex_row()
                    .items_start()
                    .gap_5()
                    .px_6()
                    .py_5()
                    .child(
                        view()
                            .flex_1()
                            .min_w_0()
                            .gap_4()
                            .child(m.group("聚焦与移动", 0..8))
                            .child(m.group("布局", 8..13))
                            .child(m.group("整页切换", 18..20))
                            .child(m.group("管理器", 13..18))
                            .child(m.group("跨屏操作", 43..47)),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w_0()
                            .gap_4()
                            .child(m.group("切换工作区", 20..29))
                            .child(m.group("移动窗口到工作区", 29..38))
                            .child(m.group("导航与标签", 38..43)),
                    ),
            ),
        )
        .child(editor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[component]
    fn ShortcutsHarness() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("shortcuts")
            .content(|| {
                let dir = stored(tempfile::tempdir().unwrap());
                overview(dir.with(|d| d.path().join("settings.toml")))
            })
            .into_element()
    }

    #[test]
    fn all_actions_are_exposed_in_the_overview() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ShortcutsHarness>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(960.), px(900.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:shortcut-save").unwrap();
        for action in catalog() {
            let selector = format!("id:{}", action.name);
            assert!(
                app.screen().layout(&selector).unwrap().is_some(),
                "{selector}"
            );
        }
    }
}
