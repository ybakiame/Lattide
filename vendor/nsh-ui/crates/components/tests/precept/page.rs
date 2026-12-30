//! A host-owned frame with only the current page mounted. All edits are local.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette,
    button::{ButtonVariant, button_fn, nav_button_named},
    chrome,
    form::{self, FieldNote},
    icon::icons,
    input::input,
    list, nav,
    scale::{self, ControlSize, Type, space},
    status::{self, BadgeTone},
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Limits,
    Review,
    Sync,
}

#[derive(Clone, Copy)]
struct Locale(Signal<bool>);
impl Locale {
    fn label(self, zh: &'static str, en: &'static str) -> impl Fn() -> SharedString + Copy {
        move || if self.0.get() { en.into() } else { zh.into() }
    }
    fn toggle(self) {
        self.0.update(|v| *v = !*v)
    }
}

pub fn frame(p: impl Palette, initial: Page, english: bool, error: bool) -> impl IntoElement {
    let lang = Locale(signal(english));
    let current = signal(initial);
    let hidden = signal(false);
    let sidebar = move || window().width.0 >= scale::NARROW && !hidden.get();
    let counts = signal(None::<usize>);
    let fields = [
        signal(if error { "201" } else { "20" }.to_owned()),
        signal("36".to_owned()),
        signal("8".to_owned()),
    ];
    let values = signal(["20".to_owned(), "36".to_owned(), "8".to_owned()]);
    let entries = [
        (
            Page::Review,
            "nav.review",
            "待审阅",
            "Review",
            icons::LIST_TODO,
        ),
        (Page::Sync, "nav.sync", "个人同步", "Sync", icons::LOCK),
        (
            Page::Limits,
            "nav.settings",
            "设置",
            "Settings",
            icons::SLIDERS,
        ),
    ];
    on_key("f6", move |_| lang.toggle());
    let scope = move || {
        view()
            .px(scale::gap)
            .py(scale::field_gap)
            .child(Type::Emphasis.apply("alpha").text_color(move || p().text))
            .child(
                Type::Caption
                    .apply(lang.label("master · 有变更", "master · changes"))
                    .text_color(move || p().muted),
            )
    };
    view()
        .size_full()
        .flex_row()
        .bg(move || p().background)
        .child(when(sidebar, move || {
            let mut links = view().gap(px(space::XS)).p(px(space::SM));
            for (key, id, zh, en, icon) in entries {
                let name = lang.label(zh, en);
                let mut link = nav_button_named(
                    p,
                    id,
                    name,
                    icon,
                    move || current.get() == key,
                    move || current.set(key),
                );
                if key == Page::Review {
                    link = link
                        .accessibility_label(move || {
                            Some(match counts.get() {
                                Some(n) => format!("{} {n}", name()).into(),
                                None => name(),
                            })
                        })
                        .child(when(
                            move || counts.get().is_some(),
                            move || {
                                nav::nav_count_pill(p, move || counts.get().unwrap_or_default())
                            },
                        ));
                }
                links = links.child(link);
            }
            view().w(px(scale::SIDEBAR_DEFAULT)).flex_shrink_0().child(
                nav::sidebar(p, links).leading(scope()).trailing(
                    view().p(scale::gap).child(
                        Type::Supporting
                            .apply(lang.label("本地预览", "Local preview"))
                            .text_color(move || p().muted),
                    ),
                ),
            )
        }))
        .child(scale::content_pane(move || {
            let header = view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(when(
                    || window().width.0 >= scale::NARROW,
                    move || {
                        button_fn(p, move || {
                            if hidden.get() {
                                lang.label("展开侧栏", "Show sidebar")()
                            } else {
                                lang.label("收起侧栏", "Hide sidebar")()
                            }
                        })
                        .test_id("sidebar.toggle")
                        .leading_icon(icons::PANEL_LEFT)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Compact)
                        .on_press(move || hidden.update(|v| *v = !*v))
                    },
                ))
                .child(when(
                    || window().width.0 < scale::NARROW,
                    move || {
                        let mut menu = nav::sidebar_menu(p, lang.label("页面", "Pages"));
                        for (key, id, zh, en, _) in entries {
                            menu = menu.child(
                                nsh_ui_components::table::command(
                                    p,
                                    lang.label(zh, en),
                                    move || current.set(key),
                                )
                                .test_id(&format!("menu.{id}"))
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(space::SM))
                                .child(when(
                                    move || current.get() == key,
                                    || {
                                        nsh_ui_components::icon::glyph(
                                            icons::CHECK,
                                            ControlSize::Regular.icon(),
                                        )
                                    },
                                )),
                            );
                        }
                        menu
                    },
                ))
                .child(when(move || !sidebar(), scope))
                .child(
                    button_fn(p, lang.label("English", "简体中文"))
                        .test_id("locale")
                        .size(ControlSize::Compact)
                        .variant(ButtonVariant::Ghost)
                        .on_press(move || lang.toggle()),
                );
            chrome::page_frame(p).child(
                chrome::page_column()
                    .flex_1()
                    .min_h_0()
                    .py(scale::gap)
                    .gap(scale::gap)
                    .child(header)
                    .child(dynamic(move || {
                        let page = current.get();
                        untracked(move || match page {
                            Page::Limits => limits(p, lang, fields, values).into_element(),
                            Page::Review => review(p, lang, counts).into_element(),
                            Page::Sync => sync(p, lang).into_element(),
                        })
                    })),
            )
        }))
}

fn limits(
    p: impl Palette,
    lang: Locale,
    fields: [Signal<String>; 3],
    values: Signal<[String; 3]>,
) -> impl IntoElement {
    let mut rows = view().gap(scale::field_gap);
    let valid = move |i: usize| {
        fields[i].with(|v| {
            v.parse::<u32>()
                .is_ok_and(|n| (1..=if i == 2 { 64 } else { 200 }).contains(&n))
        })
    };
    let invalid = move || (0..3).any(|i| !valid(i));
    let dirty = move || {
        values.with(|v| {
            fields
                .iter()
                .zip(v)
                .any(|(field, s)| field.with(|value| value != s))
        })
    };
    for (i, (id, zh, en)) in [
        (
            "limits.sessions",
            "每个项目保留的会话数（1–200）",
            "Sessions kept per project (1–200)",
        ),
        (
            "limits.items",
            "每个会话的工作项数（1–200）",
            "Items per session (1–200)",
        ),
        (
            "limits.constraints",
            "每个会话的约束数（1–64）",
            "Constraints per session (1–64)",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let label = lang.label(zh, en);
        let field = fields[i];
        let message = if i == 2 {
            (
                "请输入 1 到 64 的整数。",
                "Enter a whole number from 1 to 64.",
            )
        } else {
            (
                "请输入 1 到 200 的整数。",
                "Enter a whole number from 1 to 200.",
            )
        };
        let note = computed(move || {
            (!valid(i)).then(|| FieldNote::Error(lang.label(message.0, message.1)()))
        });
        let editor = input(p, label)
            .test_id(id)
            .width(scale::NUMERIC_INPUT)
            .auto_correct(false)
            .max_length(3)
            .value(move || field.get())
            .on_change(move |v| field.set(v.into()))
            .invalid(move || !valid(i))
            .description(move || {
                note.with(|v| v.as_ref().map(FieldNote::text).unwrap_or_default())
            });
        rows = rows.child(form::aligned_row_with_width(
            p,
            label,
            scale::LONG_FORM_LABEL,
            || None,
            editor,
            move || note.get(),
        ));
    }
    let summary = move || {
        if invalid() {
            lang.label("请检查会话限制", "Check the limits")()
        } else if dirty() {
            lang.label("有未保存的更改", "Unsaved changes")()
        } else {
            lang.label("没有未保存的更改", "No pending changes")()
        }
    };
    let help = lang.label(
        "降低上限后，已有会话仍可查看。超出上限时无法新增内容。",
        "Lowering a limit keeps existing sessions readable and blocks new entries beyond the cap.",
    );
    let section = list::section_fn(p, lang.label("工作会话限制", "Work-session limits"))
        .child(Type::Body.apply(help).text_color(move || p().muted));
    let actions = view()
        .flex_row()
        .gap(px(space::SM))
        .child(
            button_fn(p, lang.label("还原", "Revert"))
                .test_id("limits.revert")
                .disabled(move || !dirty())
                .on_press(move || {
                    for (field, v) in fields.into_iter().zip(values.get()) {
                        field.set(v);
                    }
                }),
        )
        .child(
            button_fn(p, lang.label("保存限制", "Save limits"))
                .variant(ButtonVariant::Primary)
                .test_id("limits.save")
                .disabled(move || invalid() || !dirty())
                .on_press(move || values.set(fields.map(|f| f.get()))),
        );
    let tone = move || {
        if invalid() {
            BadgeTone::Danger
        } else {
            BadgeTone::Neutral
        }
    };
    view()
        .flex_1()
        .min_h_0()
        .gap(scale::field_gap)
        .child(chrome::page_title(p, lang.label("设置", "Settings")))
        .child(
            scroll().flex_1().min_h_0().child(
                view()
                    .max_w(px(scale::FORM))
                    .gap(scale::field_gap)
                    .child(section)
                    .child(rows),
            ),
        )
        .child(status::action_bar(p, summary, tone, view(), actions))
}

fn review(p: impl Palette, lang: Locale, count: Signal<Option<usize>>) -> impl IntoElement {
    let personal = signal(false);
    let mut tabs = chrome::segmented_bar(lang.label("审阅范围", "Review scope"), p, scale::radius);
    for (key, id, zh, en) in [
        (false, "review.scope.project", "本项目", "Project"),
        (true, "review.scope.personal", "个人", "Personal"),
    ] {
        tabs = tabs.child(
            chrome::counted_tab_sized(
                lang.label(zh, en),
                move || if key { Some(0) } else { count.get() },
                move || personal.get() == key,
                move || personal.set(key),
                p,
                scale::radius,
                ControlSize::Compact,
            )
            .test_id(id),
        );
    }
    let refresh = button_fn(p, lang.label("重新读取", "Refresh"))
        .leading_icon(icons::REFRESH)
        .test_id("review.refresh")
        .size(ControlSize::Compact)
        .on_press(move || {
            count.update(|v| {
                *v = match v {
                    None => Some(0),
                    Some(0) => Some(1),
                    _ => None,
                }
            })
        });
    view()
        .gap(scale::field_gap)
        .child(chrome::page_toolbar(
            p,
            lang.label("待审阅", "Review"),
            refresh,
        ))
        .child(tabs)
        .child(
            Type::Body
                .apply(move || match (personal.get(), count.get()) {
                    (false, None) => lang.label(
                        "尚未读取项目建议。",
                        "Project suggestions have not been read yet.",
                    )(),
                    (false, Some(1)) => lang.label(
                        "建议在提交前检查 Rust 格式。",
                        "Check Rust formatting before committing.",
                    )(),
                    _ => lang.label(
                        "当前范围内没有待审阅的建议。",
                        "No pending suggestions in this scope.",
                    )(),
                })
                .text_color(move || p().muted),
        )
}

fn sync(p: impl Palette, lang: Locale) -> impl IntoElement {
    let secret = signal("sample-only".to_owned());
    let note = signal(String::new());
    let password = lang.label("导出口令", "Export password");
    let value = lang.label("手动合并的内容", "Merged text");
    scroll().flex_1().min_h_0().child(
        view()
            .max_w(px(scale::FORM))
            .gap(scale::section_gap)
            .child(chrome::page_title(
                p,
                lang.label("个人同步", "Personal sync"),
            ))
            .child(form::aligned_row(
                p,
                password,
                || None,
                input(p, password)
                    .test_id("sync.export.password")
                    .password()
                    .max_length(1024)
                    .value(move || secret.get())
                    .on_change(move |v| secret.set(v.to_owned())),
                || None,
            ))
            .child(form::aligned_row(
                p,
                value,
                || None,
                input(p, value)
                    .test_id("sync.manual.value")
                    .placeholder(lang.label("输入要保留的内容", "Enter the text to keep"))
                    .multiline(4)
                    .max_length(4096)
                    .value(move || note.get())
                    .on_change(move |v| note.set(v.into())),
                || None,
            )),
    )
}
