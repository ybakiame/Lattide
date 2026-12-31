use super::*;
use crate::popup;
use ::ui::{icon::Lucide, setting::numeric_row_named};
use lattide_config::{PanelSettings, PanelWidth};
use lattide_desktop_shell::{bar_palette, switcher::Panel};

fn preview(draft: Signal<Config>) -> impl IntoElement {
    let style = move || draft.with(|c| c.panels);
    let gap = move || px(f32::from(style().gap));
    let colors = move || draft.with(|c| bar_palette(c.appearance()));
    let rgb = |v| AdaptiveColor::rgb(v, v);
    preview_frame()
        .child(
            view()
                .h(px(36.))
                .px_4()
                .flex_row()
                .items_center()
                .gap_3()
                .bg(move || rgb(colors().base))
                .child(
                    text("LT")
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || rgb(colors().accent)),
                )
                .child(view().flex_1())
                .child(
                    text("09:41")
                        .text_size(scaled_text(13.))
                        .text_color(move || rgb(colors().text)),
                )
                .child(
                    view()
                        .text_color(move || rgb(colors().accent))
                        .child(icon::symbol(Lucide::Volume2, 17.)),
                ),
        )
        .child(
            view().h(px(148.)).items_end().pt(gap).px(gap).child(
                view()
                    .relative()
                    .w(move || px(Panel::Volume.width(style().width)))
                    .max_w_full()
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(move || palette().background)
                    .h(px(96.))
                    .pt_3()
                    .child(popup::volume::sample(false, move || {
                        draft.with_untracked(lattide_desktop_shell::widget::volume_step)
                    }))
                    .child(popup::accent_line(move || style().accent_line)),
            ),
        )
}

pub(super) fn editor(draft: Signal<Config>) -> impl IntoElement {
    let style = move || draft.with(|c| c.panels);
    let width = move |id, label, choice| {
        option_button(
            palette,
            id,
            label,
            move || style().width == choice,
            move || draft.update(|c| c.panels.width = choice),
        )
    };
    view()
        .gap_4()
        .child(preview(draft))
        .child(
            text("可拖动滑块或滚动鼠标试调，系统音量保持不变。")
                .text_size(scaled_text(13.5))
                .text_color(move || palette().muted),
        )
        .child(
            section("面板样式")
                .description("同时应用到日历、音量、窗口列表和固定侧栏")
                .child(
                    setting_row(
                        palette,
                        "面板宽度",
                        option_group(palette)
                            .child(width("panel-compact", "紧凑", PanelWidth::Compact))
                            .child(width("panel-standard", "标准", PanelWidth::Standard))
                            .child(width("panel-wide", "宽松", PanelWidth::Wide)),
                    )
                    .divided(true),
                )
                .child(
                    text(move || {
                        let [calendar, volume, switcher] =
                            [Panel::Calendar, Panel::Volume, Panel::Switcher]
                                .map(|p| p.width(style().width));
                        format!("日历 {calendar} px    音量 {volume} px    窗口列表 {switcher} px")
                    })
                    .test_id("panel-sizes")
                    .px_5()
                    .pb_3()
                    .text_color(move || palette().muted)
                    .text_size(scaled_text(13.)),
                )
                .child(numeric_row_named(
                    palette,
                    "panel-gap",
                    "面板间距",
                    (0., 24., 1.),
                    " px",
                    move || style().gap.into(),
                    move |v| draft.update(|c| c.panels.gap = v as u8),
                ))
                .child(
                    setting_row(
                        palette,
                        "弹窗标题栏",
                        switch(
                            palette,
                            || "弹窗标题栏".into(),
                            move || style().show_header,
                            || false,
                            move |v| draft.update(|c| c.panels.show_header = v),
                        )
                        .test_id("panel-header"),
                    )
                    .help("在组件弹窗和窗口列表顶部显示标题、停靠和关闭按钮。侧栏始终显示。")
                    .divided(true),
                )
                .child(
                    setting_row(
                        palette,
                        "主题色顶线",
                        switch(
                            palette,
                            || "主题色顶线".into(),
                            move || style().accent_line,
                            || false,
                            move |v| draft.update(|c| c.panels.accent_line = v),
                        )
                        .test_id("panel-line"),
                    )
                    .help("在面板顶部显示一条细线，颜色跟随主题")
                    .divided(true),
                )
                .child(
                    setting_row(
                        palette,
                        "恢复默认样式",
                        labelled_button(
                            "还原",
                            "panel-reset",
                            "恢复默认面板样式",
                            || false,
                            move || draft.update(|c| c.panels = PanelSettings::default()),
                        ),
                    )
                    .help("仅重置面板宽度、间距、标题栏和顶线")
                    .divided(true),
                ),
        )
}
