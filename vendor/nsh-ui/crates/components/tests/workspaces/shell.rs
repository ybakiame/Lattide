//! Local control center for testing navigation across independent page types.
use super::{page, rulesets, subscription, timing};
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    button::button,
    chrome,
    icon::icons,
    nav::{DesktopLabels, Destination, History, desktop},
    scale,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Subscription,
    Workspaces,
    Timing,
    Rules,
}

const PAGES: &[Destination<Page>] = &[
    Destination {
        key: Page::Workspaces,
        id: "nav.workspaces",
        group: "桌面",
        label: "工作区",
        icon: icons::COLUMNS,
    },
    Destination {
        key: Page::Timing,
        id: "nav.timing",
        group: "桌面",
        label: "窗口过渡",
        icon: icons::CLOCK,
    },
    Destination {
        key: Page::Subscription,
        id: "nav.subscription",
        group: "网络",
        label: "订阅设置",
        icon: icons::LINK,
    },
    Destination {
        key: Page::Rules,
        id: "nav.rules",
        group: "网络",
        label: "规则集",
        icon: icons::SHIELD_CHECK,
    },
];

pub fn page(p: impl Palette, scene: page::Scene, initial: Page, retry: bool) -> impl IntoElement {
    let dirty = signal(false);
    let pending = signal(false);
    let history = signal(History::new(initial));
    let shortcuts = signal(false);
    let frame = desktop(
        p,
        "控制中心",
        DesktopLabels::ZH_CN,
        PAGES,
        history,
        move |key| {
            (history.with(|h| h.current() != key)
                && match key {
                    Page::Workspaces => dirty.get(),
                    Page::Subscription => pending.get(),
                    _ => false,
                })
            .then_some("未保存")
        },
        move |key| match key {
            Page::Workspaces => {
                page::with_status(p, scene, move |value| dirty.set(value)).into_element()
            }
            Page::Subscription => subscription::page(
                p,
                retry,
                move || history.with(|h| h.current() == Page::Subscription),
                move |v| pending.set(v),
            )
            .into_element(),
            Page::Timing => timing::page(p, false).into_element(),
            Page::Rules => rulesets::page(p, rulesets::Scene::List).into_element(),
        },
    )
    .command("global.shortcuts", "快捷键", icons::COMMAND, move || {
        shortcuts.set(true)
    });
    view().size_full().child(frame).child(when(
        move || shortcuts.get(),
        move || {
            let close = move || shortcuts.set(false);
            chrome::editor_dialog(
                p,
                "shortcuts",
                "键盘快捷键",
                view()
                    .gap(scale::gap)
                    .child(nsh_ui_components::list::detail(p, "后退", "Alt + 左方向键"))
                    .child(nsh_ui_components::list::detail(p, "前进", "Alt + 右方向键")),
                button(p, "关闭").test_id("shortcuts.close").on_press(close),
                close,
            )
        },
    ))
}
