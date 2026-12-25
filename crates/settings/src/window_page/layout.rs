//! Controls shared between global layout and per-window placement.
use crate::{rules::Scope, ui::*};
use ::ui::{chip::chip, motion, scaled_text};
use lattide_config::{Center, Config, Placement, Style, WorkspaceLayout};
use nsh_core::prelude::*;

pub(crate) fn choice(
    id: &'static str,
    label: &'static str,
    selected: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    chip(palette, label, || px(6.).into())
        .test_id(id)
        .selected(selected)
        .on_press(press)
}

pub(super) fn slider(
    id: &'static str,
    label: &'static str,
    range: (f64, f64, f64),
    unit: &'static str,
    get: impl Fn() -> u16 + Copy + 'static,
    set: impl Fn(u16) + Copy + 'static,
) -> impl IntoElement {
    let change = move |n: f64| set(n as u16);
    let track = ::ui::slider(
        range,
        move || f64::from(get()),
        || false,
        move || label.into(),
        change,
        change,
        ::ui::SliderStyle {
            colors: move || ::ui::slider_colors(palette()),
            thickness: 6.,
            duration: || motion::duration(motion::FAST_MS, reduce_motion()),
        },
    )
    .test_id(id);
    let value = text(move || format!("{}{unit}", get()))
        .text_size(scaled_text(14.))
        .text_color(palette().text);
    setting_row(
        palette,
        label,
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .w(px(294.))
            .child(view().flex_1().min_w_0().child(track))
            .child(view().w(px(64.)).items_end().child(value)),
    )
    .divided(true)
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
                view()
                    .flex_row()
                    .gap_1()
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
    let selected = signal(0usize);
    let count = move || draft.with(|c| c.width_presets.len());
    let at = move || selected.get().min(count().saturating_sub(1));
    let add = move || {
        draft.update(|c| {
            if let Some(w) = (20..=100).find(|w| !c.width_presets.contains(w)) {
                c.width_presets.push(w);
            }
        });
        selected.set(count() - 1)
    };
    let remove = move || {
        let i = at();
        draft.update(|c| {
            if c.width_presets.len() > 1 {
                c.width_presets.remove(i);
            }
        });
        selected.set(i.min(count() - 1))
    };
    let reorder = move |delta: isize| {
        let i = at();
        if let Some(j) = i.checked_add_signed(delta).filter(|j| *j < count()) {
            draft.update(|c| c.width_presets.swap(i, j));
            selected.set(j);
        }
    };
    let tools = view()
        .flex_row()
        .gap_1()
        .child(choice(
            "preset-back",
            "上一档",
            || false,
            move || selected.set((at() + count() - 1) % count()),
        ))
        .child(choice(
            "preset-next",
            "下一档",
            || false,
            move || selected.set((at() + 1) % count()),
        ))
        .child(when(
            move || count() < 81,
            move || choice("preset-add", "新增", || false, add),
        ))
        .child(when(
            move || count() > 1,
            move || choice("preset-remove", "删除", || false, remove),
        ));
    section("列宽预设")
        .child(
            setting_row(
                palette,
                move || format!("第 {} 档，共 {} 档", at() + 1, count()),
                tools,
            )
            .help("切换列宽时按顺序循环")
            .divided(true),
        )
        .child(slider(
            "preset-width",
            "预设宽度",
            (20., 100., 1.),
            "%",
            move || {
                let i = at();
                draft.with(|c| c.width_presets[i] as u16)
            },
            move |n| {
                let i = at();
                draft.update(|c| c.width_presets[i] = n as u8)
            },
        ))
        .child(
            setting_row(
                palette,
                "循环顺序",
                view()
                    .flex_row()
                    .gap_1()
                    .child(when(
                        move || at() > 0,
                        move || choice("preset-earlier", "向前移", || false, move || reorder(-1)),
                    ))
                    .child(when(
                        move || at() + 1 < count(),
                        move || choice("preset-later", "向后移", || false, move || reorder(1)),
                    )),
            )
            .help(move || {
                draft.with(|c| {
                    c.width_presets
                        .iter()
                        .map(|w| format!("{w}%"))
                        .collect::<Vec<_>>()
                        .join(" → ")
                })
            })
            .divided(true),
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
    let modes = view()
        .flex_row()
        .gap_1()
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
        .child(
            text("未单独设置时沿用窗口效果的过渡时长")
                .px_4()
                .pb_3()
                .text_size(scaled_text(13.))
                .text_color(palette().muted),
        )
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

pub(super) fn opening(draft: Signal<Config>, scope: Signal<Scope>) -> impl IntoElement {
    let read = move || draft.with(|c| scope.get().style_ref(c).cloned().unwrap_or_default());
    let write = move |update: &dyn Fn(&mut Style)| {
        draft.update(|c| {
            if let Some(style) = scope.get().style(c) {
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
                        view()
                            .flex_row()
                            .gap_1()
                            .child(position("open-inherit", "继承", None))
                            .child(position("open-left", "左侧", Some(Placement::Left)))
                            .child(position("open-right", "右侧", Some(Placement::Right)))
                            .child(position("open-first", "首列", Some(Placement::First))),
                    )
                    .child(
                        view()
                            .flex_row()
                            .gap_1()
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
                view()
                    .flex_row()
                    .gap_1()
                    .child(focus("focus-inherit", "继承", None))
                    .child(focus("focus-yes", "聚焦", Some(true)))
                    .child(focus("focus-no", "后台", Some(false))),
            )
            .divided(true),
        )
}
