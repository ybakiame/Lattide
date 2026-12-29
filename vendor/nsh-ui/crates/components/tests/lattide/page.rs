//! Local excerpts of Lattide's status bar and window rule editor.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    arrange::{Position, interactive_board},
    button::{ButtonVariant, button},
    chrome::{self, EditorSize},
    form,
    input::input,
    list,
    scale::{self, Type, space},
    setting::setting_row,
    switch::switch,
    table,
};

const WIDGETS: [(&str, &str); 10] = [
    ("启动器", "widget.launcher"),
    ("工作区", "widget.desktops"),
    ("窗口标题", "widget.title"),
    ("媒体", "widget.media"),
    ("控制中心", "widget.control"),
    ("时钟", "widget.clock"),
    ("CPU", "widget.cpu"),
    ("内存", "widget.memory"),
    ("音量", "widget.volume"),
    ("构建状态", "widget.build"),
];

pub fn board(p: impl Palette, empty: bool, long: bool) -> impl IntoElement {
    let name = move |key: usize| match (long, key) {
        (true, 6) => "开发环境构建状态 · 桌面客户端",
        (true, 7) => "开发环境构建状态 · 移动客户端",
        _ => WIDGETS[key].0,
    };
    let mut order = [vec![0, 1], vec![2], vec![3, 4, 5], vec![6, 7, 8, 9]];
    if empty {
        order[1].clear();
        order[3].push(2);
    }
    let lanes = signal(order);
    let selected = signal(5usize);
    let refs = stored(WIDGETS.map(|_| element_ref()));
    let place = move |key: usize, target: Position| {
        lanes.update(|lanes| {
            for lane in lanes.iter_mut() {
                lane.retain(|&k| k != key);
            }
            let lane = &mut lanes[target.lane];
            lane.insert(target.index.min(lane.len()), key);
        });
        selected.set(key);
        nsh_core::element::after_render(move || refs.with(|r| r[key]).focus());
    };
    let board = interactive_board(
        p,
        ["左区", "中区", "右区", "已隐藏"],
        move || lanes.get(),
        move |k| (name(k).into(), WIDGETS[k].1.into()),
        selected,
        place,
        move |key, chip| {
            let mut menu = nsh_base::context_menu()
                .trigger(chip.focus_ref(refs.with(|r| r[key])))
                .margin(px(space::SM))
                .popup_style(move |s| {
                    chrome::popup_surface(
                        s.min_w(px(scale::MENU_MIN)).p(px(space::XS)),
                        p,
                        scale::overlay_radius,
                    )
                });
            for (lane, (id, label)) in [
                ("move.left", "移至左区"),
                ("move.center", "移至中区"),
                ("move.right", "移至右区"),
                ("move.hidden", "隐藏"),
            ]
            .into_iter()
            .enumerate()
            {
                menu = menu.child(
                    table::command(p, label, move || {
                        place(
                            key,
                            Position {
                                lane,
                                index: usize::MAX,
                            },
                        )
                    })
                    .test_id(id)
                    .disabled(move || lanes.with(|v| v[lane].contains(&key))),
                );
            }
            menu.into_element()
        },
    );
    chrome::page_frame(p).child(
        scroll().size_full().child(
            view().w_full().items_center().child(
                chrome::page_column()
                    .py(scale::page_inset)
                    .gap(scale::field_gap)
                    .child(chrome::page_header(
                        p,
                        "顶栏编排",
                        "拖动调整位置，右键或 Shift+F10 移动分区。",
                    ))
                    .child(board)
                    .child(
                        Type::Supporting
                            .apply(move || format!("已选择 · {}", name(selected.get())))
                            .text_color(move || p().muted),
                    ),
            ),
        ),
    )
}

#[derive(Clone, PartialEq)]
struct Rule {
    fields: [String; 3],
    flags: [bool; 6],
}

pub fn rule(p: impl Palette, open: bool, effects: bool) -> impl IntoElement {
    let showing = signal(open);
    let trigger = element_ref();
    let rule = signal(Rule {
        fields: ["WindowsTerminal.exe".into(), String::new(), String::new()],
        flags: [false, true, false, true, true, false],
    });
    chrome::page_frame(p)
        .child(
            chrome::page_column()
                .py(scale::page_inset)
                .gap(scale::section_gap)
                .child(chrome::page_title(p, "窗口规则"))
                .child(
                    setting_row(
                        p,
                        "终端",
                        button(p, "编辑规则")
                            .test_id("rule.open")
                            .focus_ref(trigger)
                            .on_press(move || showing.set(true)),
                    )
                    .flush()
                    .help(move || rule.with(|r| r.fields[0].clone())),
                ),
        )
        .child(when(
            move || showing.get(),
            move || {
                let draft = signal(rule.get_untracked());
                let tab = signal(effects);
                let close = move || {
                    showing.set(false);
                    trigger.focus();
                };
                let tabs = chrome::segmented_bar(|| "规则设置".into(), p, scale::radius)
                    .child(
                        chrome::segmented_tab(
                            || "匹配与布局".into(),
                            move || !tab.get(),
                            move || tab.set(false),
                            p,
                            scale::radius,
                        )
                        .test_id("rule.match"),
                    )
                    .child(
                        chrome::segmented_tab(
                            || "窗口效果".into(),
                            move || tab.get(),
                            move || tab.set(true),
                            p,
                            scale::radius,
                        )
                        .test_id("rule.effects"),
                    );
                let toggle = move |i: usize, id: &'static str, name: &'static str| {
                    setting_row(
                        p,
                        name,
                        switch(
                            p,
                            move || name.into(),
                            move || draft.with(|d| d.flags[i]),
                            || false,
                            move |v| draft.update(|d| d.flags[i] = v),
                        )
                        .test_id(id),
                    )
                    .flush()
                    .divided(true)
                };
                let fields = dynamic(move || {
                    if tab.get() {
                        list::section(p, "窗口装饰")
                            .child(toggle(3, "effect.border", "显示活动窗口边框"))
                            .child(toggle(4, "effect.shadow", "显示窗口阴影"))
                            .child(toggle(5, "effect.fade", "淡化非活动窗口"))
                            .into_element()
                    } else {
                        let mut inputs = view().gap(scale::field_gap);
                        for (i, (id, label)) in [
                            ("rule.exe", "程序文件名"),
                            ("rule.title", "窗口标题包含的文字"),
                            ("rule.class", "窗口类名"),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            let control = input(p, label)
                                .test_id(id)
                                .value(move || draft.with(|d| d.fields[i].clone()))
                                .on_change(move |s| draft.update(|d| d.fields[i] = s.into()));
                            inputs = inputs.child(form::aligned_row(
                                p,
                                label,
                                || None,
                                control,
                                || None,
                            ));
                        }
                        view()
                            .gap(scale::section_gap)
                            .child(list::section(p, "规则匹配").child(inputs))
                            .child(
                                list::section(p, "新窗口布局")
                                    .child(toggle(0, "layout.float", "保持浮动"))
                                    .child(toggle(1, "layout.workspace", "指定工作区"))
                                    .child(toggle(2, "layout.focus", "打开时聚焦")),
                            )
                            .into_element()
                    }
                });
                let actions = view()
                    .flex_row()
                    .gap(px(space::SM))
                    .child(button(p, "取消").test_id("rule.cancel").on_press(close))
                    .child(
                        button(p, "写入草稿")
                            .variant(ButtonVariant::Primary)
                            .test_id("rule.apply")
                            .on_press(move || {
                                rule.set(draft.get());
                                close();
                            }),
                    );
                chrome::editor_dialog(p, "rule.editor", "编辑规则", fields, actions, close)
                    .size(EditorSize::Wide)
                    .header(tabs)
                    .reset_scroll_on(move || tab.get())
            },
        ))
}
