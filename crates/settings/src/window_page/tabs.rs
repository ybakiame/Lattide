//! The sample renders the draft, without enumerating applications or moving windows.
use super::layout::{choice, slider};
use crate::ui::*;
use ::ui::{icon, scaled_text};
use lattide_config::{Backdrop, Config, TabMode, TabSettings};
use nsh_core::prelude::*;

fn sample(t: TabSettings, single: bool, theme: lattide_config::Appearance) -> impl IntoElement {
    let colors = lattide_desktop_shell::bar_palette(theme);
    let color = |rgb| AdaptiveColor::rgb(rgb, rgb);
    let hidden = t.mode == TabMode::Hidden || (single && t.hide_single);
    let side = t.mode == TabMode::Indicator;
    let alpha = match t.backdrop {
        Backdrop::Off => 1.,
        Backdrop::Mica => 0.91,
        Backdrop::Acrylic => 0.8,
    };
    let entries = [
        ("编辑器", icon::icons::CODE),
        ("终端", icon::icons::TERMINAL),
        ("文件", icon::icons::FOLDER),
    ];
    let gap = px(f32::from(t.gap));
    let height = if t.mode == TabMode::Stacked && !single {
        t.height.saturating_mul(3)
    } else {
        t.height
    };
    let limit = if side { 4 } else { height / 2 };
    let titles = view()
        .rounded(px(f32::from(t.radius.min(limit))))
        .overflow_hidden()
        .style_when(
            move || side,
            |s| s.gap_0p5().bg(color(colors.base).opacity(alpha)),
        )
        .style_when(move || t.mode == TabMode::Tabbed, |s| s.flex_row())
        .children(
            entries
                .into_iter()
                .take(if single { 1 } else { 3 })
                .enumerate()
                .map(move |(i, (title, glyph))| {
                    let active = i == 0;
                    if side {
                        return view()
                            .w(px(8.))
                            .flex_1()
                            .bg(color(if active { colors.accent } else { colors.muted }))
                            .into_element();
                    }
                    let ink = color(if active { colors.accent } else { colors.text });
                    view()
                        .h(px(f32::from(t.height)))
                        .min_w_0()
                        .style_when(move || t.mode == TabMode::Tabbed, |s| s.flex_1())
                        .overflow_hidden()
                        .bg(color(if active {
                            colors.tab_active
                        } else {
                            colors.base
                        })
                        .opacity(alpha))
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .items_center()
                                .px_3()
                                .gap_2()
                                .text_color(ink)
                                .children(t.icons.then(|| icon::glyph(glyph, 16.)))
                                .child(
                                    text(title)
                                        .text_color(ink)
                                        .text_size(scaled_text(14.))
                                        .truncate(),
                                ),
                        )
                        .children(active.then(|| view().mx_2().h(px(2.)).bg(color(colors.accent))))
                        .into_element()
                }),
        );
    let body = view()
        .rounded_lg()
        .bg(move || palette().panel)
        .items_center()
        .justify_center()
        .min_h(px(68.))
        .style_when(move || side, |s| s.flex_1().h(px(96.)))
        .child(
            text(if hidden {
                "编辑器 · 标签已隐藏"
            } else {
                "编辑器"
            })
            .font_weight(FontWeight::MEDIUM)
            .text_size(scaled_text(14.))
            .text_color(move || palette().text),
        );
    preview_frame()
        .p_4()
        .gap(gap)
        .style_when(move || side, |s| s.flex_row())
        .children((!hidden).then_some(titles))
        .child(body)
}

pub(super) fn settings(draft: Signal<Config>) -> impl IntoElement {
    let single = signal(false);
    let registered =
        lattide_control::status().map(|keys| keys.get(&(b'T' as usize)).map(|chord| chord.label()));
    let tabs = computed(move || draft.with(|c| c.tabs));
    let mode = move |id, label, mode| {
        choice(
            id,
            label,
            move || tabs.get().mode == mode,
            move || draft.update(|c| c.tabs.mode = mode),
        )
    };
    let material = move |id, label, backdrop| {
        choice(
            id,
            label,
            move || tabs.get().backdrop == backdrop,
            move || draft.update(|c| c.tabs.backdrop = backdrop),
        )
    };
    let titles = move || matches!(tabs.get().mode, TabMode::Tabbed | TabMode::Stacked);
    let visible = move || tabs.get().mode != TabMode::Hidden;
    let toggle =
        move |id, label, read: fn(TabSettings) -> bool, write: fn(&mut TabSettings, bool)| {
            let control = switch(
                palette,
                move || SharedString::from(label),
                move || read(tabs.get()),
                || false,
                move |v| draft.update(|c| write(&mut c.tabs, v)),
            )
            .test_id(id);
            setting_row(palette, label, control).divided(true)
        };
    let modes = option_group(palette)
        .flex_wrap()
        .child(mode("tabs-tabbed", "横向标题", TabMode::Tabbed))
        .child(mode("tabs-stacked", "堆叠标题", TabMode::Stacked))
        .child(mode("tabs-indicator", "指示条", TabMode::Indicator))
        .child(mode("tabs-hidden", "隐藏", TabMode::Hidden));
    let samples = option_group(palette)
        .child(choice(
            "tabs-preview-one",
            "单窗口",
            move || single.get(),
            move || single.set(true),
        ))
        .child(choice(
            "tabs-preview-many",
            "多窗口",
            move || !single.get(),
            move || single.set(false),
        ));
    let materials = option_group(palette)
        .child(material("tabs-solid", "纯色", Backdrop::Off))
        .child(material("tabs-mica", "云母", Backdrop::Mica))
        .child(material("tabs-acrylic", "磨砂", Backdrop::Acrylic));
    section("列标签")
        .description(move || {
            let key = match &registered {
                Some(Some(key)) => key.clone(),
                Some(None) => {
                    return "切换列标签的快捷键未注册，请在快捷键总览中重新绑定。".into();
                }
                None => draft
                    .with(|c| c.shortcuts.get("toggle_tabs").cloned())
                    .unwrap_or_else(|| "Ctrl+Alt+T".into()),
            };
            format!("按 {key} 切换列模式。Ctrl 拖动标题栏可堆叠，加按 Shift 合为标签。")
        })
        .child(
            setting_row(palette, "标签样式", modes)
                .stack_when_narrow()
                .divided(true),
        )
        .child(
            setting_row(palette, "样式预览", samples)
                .stack_when_narrow()
                .help("左键切换，拖动换序或拖出拆列，中键关闭")
                .divided(true),
        )
        .child(view().px_5().pb_4().child(dynamic(move || {
            sample(tabs.get(), single.get(), draft.with(|c| c.appearance()))
        })))
        .child(when(visible, move || {
            view()
                .child(toggle(
                    "tabs-hide-single",
                    "单窗口时隐藏",
                    |t| t.hide_single,
                    |t, v| t.hide_single = v,
                ))
                .child(when(titles, move || {
                    view()
                        .child(toggle(
                            "tabs-icons",
                            "显示应用图标",
                            |t| t.icons,
                            |t, v| t.icons = v,
                        ))
                        .child(slider(
                            "tabs-height",
                            "标签高度",
                            (20., 56., 1.),
                            " px",
                            move || u16::from(tabs.get().height),
                            move |n| draft.update(|c| c.tabs.height = n as u8),
                        ))
                }))
                .child(slider(
                    "tabs-gap",
                    "与窗口的间距",
                    (0., 16., 1.),
                    " px",
                    move || u16::from(tabs.get().gap),
                    move |n| draft.update(|c| c.tabs.gap = n as u8),
                ))
                .child(slider(
                    "tabs-radius",
                    "标签圆角",
                    (0., 24., 1.),
                    " px",
                    move || u16::from(tabs.get().radius),
                    move |n| draft.update(|c| c.tabs.radius = n as u8),
                ))
        }))
        .child(
            view().style_when(move || !visible(), |s| s.hidden()).child(
                setting_row(palette, "标签材质", materials)
                    .stack_when_narrow()
                    .divided(true),
            ),
        )
}
