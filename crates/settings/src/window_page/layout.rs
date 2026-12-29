//! Controls shared between global layout and per-window placement.
use crate::{rules::Scope, ui::*};
use lattide_config::{Center, Config, Placement, Style, WorkspaceLayout};
use nsh_core::prelude::*;

pub(crate) fn choice(
    id: &'static str,
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    option_button(palette, id, label, selected, press)
}

pub(super) fn slider(
    id: &'static str,
    label: &'static str,
    range: (f64, f64, f64),
    unit: &'static str,
    get: impl Fn() -> u16 + Copy + 'static,
    set: impl Fn(u16) + Copy + 'static,
) -> impl IntoElement {
    numeric_row_named(
        palette,
        id,
        label,
        range,
        unit,
        move || f64::from(get()),
        move |n| set(n as u16),
    )
}

pub(super) fn centering(draft: Signal<Config>) -> impl IntoElement {
    let mode = |id, label, value| {
        choice(
            id,
            label,
            move || draft.with(|c| c.center == value),
            move || draft.update(|c| c.center = value),
        )
    };
    view()
        .child(
            setting_row(
                palette,
                "聚焦列居中",
                option_group(palette)
                    .child(mode("center-never", "关闭", Center::Never))
                    .child(mode("center-overflow", "按需", Center::OnOverflow))
                    .child(mode("center-always", "始终", Center::Always)),
            )
            .help(move || {
                if draft.with(|c| c.page_columns) {
                    "按页排列时优先保持整页对齐"
                } else {
                    "按需模式仅在切换前后的两列放不下时居中"
                }
            })
            .divided(true),
        )
        .child(
            setting_row(
                palette,
                "单列居中",
                switch(
                    palette,
                    || "单列居中".into(),
                    move || draft.with(|c| c.center_single),
                    || false,
                    move |v| draft.update(|c| c.center_single = v),
                )
                .test_id("center-single"),
            )
            .divided(true),
        )
}

pub(super) fn presets(draft: Signal<Config>) -> impl IntoElement {
    use ::ui::button::{ButtonVariant, button, surface_button};
    use ::ui::scaled_text;
    let editing = signal_with(None::<(usize, ElementRef)>, SignalEquals::Never);
    let add = element_ref();
    let count = move || draft.with(|c| c.width_presets.len());
    let rows = each(
        move || (0..count()).collect::<Vec<_>>(),
        |&i| i,
        move |slot, _| {
            let i = slot.get();
            let width = move || draft.with(|c| c.width_presets.get(i).copied().unwrap_or_default());
            let edit = element_ref();
            let shift = move |delta: isize| {
                draft.update(|c| {
                    if let Some(j) = i
                        .checked_add_signed(delta)
                        .filter(|&j| j < c.width_presets.len())
                    {
                        c.width_presets.swap(i, j);
                    }
                });
            };
            let action = move |key: &str, label: &'static str| {
                button(palette, label)
                    .test_id(format!("preset-{key}-{i}"))
                    .spoken(format!("{label}第 {} 档", i + 1))
                    .variant(ButtonVariant::Ghost)
            };
            view()
                .flex_row()
                .items_center()
                .px_3()
                .py_2p5()
                .gap_1()
                .border_t_1()
                .border_color(move || palette().hairline)
                .child(
                    surface_button(palette)
                        .test_id(format!("preset-edit-{i}"))
                        .spoken(move || format!("编辑第 {} 档，列宽 {}%", i + 1, width()).into())
                        .flex_1()
                        .height(40.)
                        .padding(8., 0.)
                        .gap(12.)
                        .border_width(|| 0.)
                        .focus_ref(edit)
                        .child(
                            view().w(px(20.)).child(
                                text(format!("{}", i + 1))
                                    .tabular_nums()
                                    .text_size(scaled_text(14.))
                                    .text_color(move || palette().muted),
                            ),
                        )
                        .child(
                            view().w(px(50.)).child(
                                text(move || format!("{}%", width()))
                                    .tabular_nums()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(scaled_text(15.))
                                    .text_color(move || palette().text),
                            ),
                        )
                        .child(view().flex_1().min_w_0().child(width_bar(width)))
                        .child(
                            text("编辑")
                                .text_size(scaled_text(14.))
                                .text_color(move || palette().primary),
                        )
                        .on_press(move || editing.set(Some((i, edit)))),
                )
                .child(
                    action("up", "上移")
                        .disabled(move || i == 0)
                        .on_press(move || shift(-1)),
                )
                .child(
                    action("down", "下移")
                        .disabled(move || i + 1 >= count())
                        .on_press(move || shift(1)),
                )
                .child(
                    action("remove", "删除")
                        .variant(ButtonVariant::Danger)
                        .disabled(move || count() <= 1)
                        .on_press(move || {
                            draft.update(|c| {
                                if c.width_presets.len() > 1 {
                                    c.width_presets.remove(i);
                                }
                            })
                        }),
                )
        },
    );
    view()
        .child(
            section("列宽预设")
                .description("切换列宽时按顺序循环")
                .trailing(
                    button(palette, "新增档位")
                        .test_id("preset-add")
                        .focus_ref(add)
                        .disabled(move || count() >= 81)
                        .on_press(move || editing.set(Some((count(), add)))),
                )
                .child(rows),
        )
        .child(dynamic(move || {
            let (i, trigger) = editing.get()?;
            Some(untracked(|| {
                preset_dialog(draft, i, move || {
                    editing.set(None);
                    trigger.focus();
                })
            }))
        }))
}

fn width_bar(width: impl Fn() -> u8 + 'static) -> impl IntoElement {
    view()
        .h(px(6.))
        .rounded(px(3.))
        .bg(move || palette().hairline)
        .child(
            view()
                .h_full()
                .rounded(px(3.))
                .bg(move || palette().primary)
                .w(move || relative(f32::from(width()) / 100.)),
        )
}

fn preset_dialog(
    draft: Signal<Config>,
    i: usize,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    use ::ui::{button::button, motion, scaled_text};
    let widths = draft.with(|c| c.width_presets.clone());
    let new = i == widths.len();
    let initial = widths
        .get(i)
        .copied()
        .unwrap_or_else(|| (20..=100).find(|w| !widths.contains(w)).unwrap());
    // Keep the last valid preview while the user is replacing the input.
    let input = signal(initial.to_string());
    let width = signal(initial);
    let error = computed(move || {
        let Ok(n @ 20..=100) = input.get().trim().parse::<u8>() else {
            return "请输入 20 到 100 之间的整数";
        };
        if widths.iter().enumerate().any(|(j, &w)| j != i && w == n) {
            return "已有相同列宽，请选择其他数值";
        }
        ""
    });
    let invalid = move || !error.get().is_empty();
    let confirm = move || {
        if invalid() {
            return;
        }
        draft.update(|c| {
            if new {
                c.width_presets.push(width.get());
            } else {
                c.width_presets[i] = width.get();
            }
        });
        close();
    };
    let set = move |n: f64| {
        width.set(n as u8);
        input.set(width.get().to_string());
    };
    let slider = ::ui::slider(
        (20., 100., 1.),
        move || f64::from(width.get()),
        || false,
        || "预设宽度".into(),
        set,
        set,
        ::ui::SliderStyle {
            colors: || ::ui::slider_colors(palette()),
            thickness: 6.,
            duration: || motion::duration(motion::FAST_MS, reduce_motion()),
        },
    );
    let body = scroll().flex_1().child(
        view()
            .px_5()
            .py_3()
            .gap_3()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        text("预设宽度")
                            .text_size(scaled_text(15.))
                            .text_color(move || palette().text),
                    )
                    .child(view().flex_1().px_2().child(width_bar(move || width.get())))
                    .child(
                        ::ui::input::input(palette, "预设宽度百分比")
                            .test_id("preset-input")
                            .auto_correct(false)
                            .width(84.)
                            .value(move || input.get())
                            .invalid(invalid)
                            .on_change(move |s| {
                                input.set(s.to_owned());
                                if let Ok(n @ 20..=100) = s.trim().parse::<u8>() {
                                    width.set(n);
                                }
                            })
                            .on_submit(move |_| confirm()),
                    )
                    .child(
                        text("%")
                            .text_size(scaled_text(15.))
                            .text_color(move || palette().muted),
                    ),
            )
            .child(
                view()
                    .role(AccessibilityRole::Group)
                    .test_id("preset-width")
                    .child(slider),
            )
            .child(
                text(move || {
                    if invalid() {
                        error.get()
                    } else {
                        "范围 20%–100%"
                    }
                })
                .test_id("preset-hint")
                .text_size(scaled_text(13.5))
                .text_color(move || {
                    if invalid() {
                        palette().error
                    } else {
                        palette().muted
                    }
                }),
            ),
    );
    let actions = view()
        .flex_row()
        .gap_2()
        .justify_end()
        .child(named_button("取消", "preset-cancel", || false, close))
        .child(
            button(palette, "确认")
                .test_id("preset-confirm")
                .variant(::ui::button::ButtonVariant::Primary)
                .disabled(invalid)
                .on_press(confirm),
        );
    let title = if new {
        "新增档位".to_owned()
    } else {
        format!("编辑第 {} 档", i + 1)
    };
    sized_editor_dialog(
        "preset-dialog",
        title,
        view(),
        body,
        actions,
        close,
        (460., 272.),
    )
}

pub(super) fn workspaces(draft: Signal<Config>) -> impl IntoElement {
    let index = signal(0usize);
    let name = field(
        "workspace-name",
        "工作区名称",
        move || draft.with(|c| c.workspace_names[index.get()].clone()),
        move |s| draft.update(|c| c.workspace_names[index.get()] = s.into()),
    );
    let mode = move |id, label, layout| {
        choice(
            id,
            label,
            move || {
                draft.with(|c| c.workspace_layouts.get(index.get()).copied().flatten() == layout)
            },
            move || draft.update(|c| c.set_workspace_layout(index.get(), layout)),
        )
    };
    let modes = option_group(palette)
        .child(mode("workspace-layout-inherit", "跟随全局", None))
        .child(mode(
            "workspace-layout-scroll",
            "连续",
            Some(WorkspaceLayout::Scroll),
        ))
        .child(mode(
            "workspace-layout-paged",
            "翻页",
            Some(WorkspaceLayout::Paged),
        ))
        .child(mode(
            "workspace-layout-adaptive",
            "智能填充",
            Some(WorkspaceLayout::Adaptive),
        ));
    section("工作区")
        .child(
            setting_row(
                palette,
                "动态显示工作区",
                switch(
                    palette,
                    || "动态显示工作区".into(),
                    move || draft.with(|c| c.dynamic_workspaces),
                    || false,
                    move |v| draft.update(|c| c.dynamic_workspaces = v),
                )
                .test_id("dynamic-workspaces"),
            )
            .help("保留当前、已命名和使用中的工作区，末尾预留一个空位")
            .divided(true),
        )
        .child(slider(
            "workspace-index",
            "工作区编号",
            (1., 9., 1.),
            "",
            move || index.get() as u16 + 1,
            move |v| index.set(v as usize - 1),
        ))
        .child(
            setting_row(
                palette,
                move || format!("工作区 {} 名称", index.get() + 1),
                name,
            )
            .help("留空显示编号，最多 24 个字符")
            .divided(true),
        )
        .child(
            setting_row(
                palette,
                move || format!("工作区 {} 布局", index.get() + 1),
                modes,
            )
            .help(move || {
                draft.with(|c| match c.workspace_layout(index.get()) {
                    WorkspaceLayout::Scroll => "按列连续滚动",
                    WorkspaceLayout::Paged => "按列宽分页显示",
                    WorkspaceLayout::Adaptive => "单列铺满，三列时右侧上下排列",
                })
            })
            .divided(true),
        )
}

pub(super) fn timing(draft: Signal<Config>) -> impl IntoElement {
    let row = |id,
               label,
               sid,
               caption,
               read: fn(&Config) -> Option<u16>,
               write: fn(&mut Config, Option<u16>)| {
        let has = move || draft.with(|c| read(c).is_some());
        let toggle = switch(
            palette,
            move || SharedString::from(label),
            has,
            || false,
            move |v| draft.update(|c| write(c, v.then_some(c.effects.animation_ms))),
        )
        .test_id(id);
        view()
            .child(setting_row(palette, label, toggle).divided(true))
            .child(when(has, move || {
                slider(
                    sid,
                    caption,
                    (0., 1000., 5.),
                    " ms",
                    move || draft.with(|c| read(c).unwrap_or(c.effects.animation_ms)),
                    move |ms| draft.update(|c| write(c, Some(ms))),
                )
            }))
    };
    section("独立动画时长")
        .description(move || {
            if draft.with(|c| c.theme == lattide_config::Theme::Yunagi) {
                "夕凪主题关闭窗口过渡，设置的时长仍会保留"
            } else {
                "未单独设置时沿用上方的过渡时长"
            }
        })
        .child(row(
            "scroll-timing",
            "单独设置滚动",
            "scroll-ms",
            "滚动时长",
            |c| c.scroll_ms,
            |c, v| c.scroll_ms = v,
        ))
        .child(row(
            "focus-timing",
            "单独设置聚焦",
            "focus-ms",
            "聚焦时长",
            |c| c.focus_ms,
            |c, v| c.focus_ms = v,
        ))
        .child(row(
            "resize-timing",
            "单独设置缩放",
            "resize-ms",
            "缩放时长",
            |c| c.resize_ms,
            |c, v| c.resize_ms = v,
        ))
}

pub(crate) fn opening(draft: Signal<Config>, scope: Scope) -> impl IntoElement {
    let read = move || draft.with(|c| scope.style_ref(c).cloned().unwrap_or_default());
    let write = move |update: &dyn Fn(&mut Style)| {
        draft.update(|c| {
            if let Some(style) = scope.style(c) {
                update(style)
            }
        })
    };
    let position = move |id, label, value| {
        choice(
            id,
            label,
            move || read().placement == value,
            move || write(&|s| s.placement = value),
        )
    };
    let focus = move |id, label, value| {
        choice(
            id,
            label,
            move || read().focus_on_open == value,
            move || write(&|s| s.focus_on_open = value),
        )
    };
    let workspace = switch(
        palette,
        || "指定工作区".into(),
        move || read().workspace.is_some(),
        || false,
        move |v| write(&|s| s.workspace = v.then_some(1)),
    )
    .test_id("rule-workspace-enabled");
    let width = switch(
        palette,
        || "指定列宽".into(),
        move || read().column_width.is_some(),
        || false,
        move |v| {
            let w = draft.with(|c| c.column_width);
            write(&|s| s.column_width = v.then_some(w));
        },
    )
    .test_id("rule-width-enabled");
    section("新窗口布局")
        .child(setting_row(palette, "指定工作区", workspace).divided(true))
        .child(when(
            move || read().workspace.is_some(),
            move || {
                slider(
                    "rule-workspace",
                    "目标工作区",
                    (1., 9., 1.),
                    "",
                    move || u16::from(read().workspace.unwrap_or(1)),
                    move |v| write(&|s| s.workspace = Some(v as u8)),
                )
            },
        ))
        .child(setting_row(palette, "指定列宽", width).divided(true))
        .child(when(
            move || read().column_width.is_some(),
            move || {
                slider(
                    "rule-width",
                    "初始列宽",
                    (20., 100., 1.),
                    "%",
                    move || u16::from(read().column_width.unwrap_or(50)),
                    move |v| write(&|s| s.column_width = Some(v as u8)),
                )
            },
        ))
        .child(
            setting_row(
                palette,
                "插入位置",
                view()
                    .gap_2()
                    .items_end()
                    .child(
                        option_group(palette)
                            .child(position("open-inherit", "继承", None))
                            .child(position("open-left", "左侧", Some(Placement::Left)))
                            .child(position("open-right", "右侧", Some(Placement::Right)))
                            .child(position("open-first", "首列", Some(Placement::First))),
                    )
                    .child(
                        option_group(palette)
                            .child(position("open-last", "末列", Some(Placement::Last)))
                            .child(position("open-stack", "堆叠", Some(Placement::Stack)))
                            .child(position("open-tab", "标签页", Some(Placement::Tab))),
                    ),
            )
            .help("堆叠和标签页沿用目标列宽")
            .divided(true),
        )
        .child(
            setting_row(
                palette,
                "打开时聚焦",
                option_group(palette)
                    .child(focus("focus-inherit", "继承", None))
                    .child(focus("focus-yes", "聚焦", Some(true)))
                    .child(focus("focus-no", "后台", Some(false))),
            )
            .divided(true),
        )
}
