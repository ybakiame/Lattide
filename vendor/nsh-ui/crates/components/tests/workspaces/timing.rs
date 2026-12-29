//! In-memory version of Lattide's window transition preferences. Overrides
//! start at the current duration, and switching one off restores inheritance.
use nsh_core::prelude::*;
use nsh_ui_components::{
    Palette, chrome, list, scale,
    setting::{NumericField, setting_row},
    switch::switch,
};

const RANGE: (f64, f64, f64) = (0., 1000., 5.);

pub fn page(p: impl Palette, paused: bool) -> impl IntoElement {
    let default_ms = signal(175.);
    let overrides = [
        ("scroll-timing", "滚动", "scroll-ms", "滚动时长", Some(240.)),
        ("focus-timing", "聚焦", "focus-ms", "聚焦时长", None),
        ("resize-timing", "缩放", "resize-ms", "缩放时长", Some(95.)),
    ];
    let mut rows = view();
    for (id, name, slider_id, caption, initial) in overrides {
        let duration = signal(initial);
        let enabled = move || duration.get().is_some();
        let toggle = switch(
            p,
            move || format!("单独设置{name}时长").into(),
            enabled,
            move || paused,
            move |on| duration.set(on.then(|| default_ms.get())),
        )
        .test_id(id);
        // Keep both the switch and the following rows under the pointer.
        // An inherited value still follows the default while its slider is inert.
        let control = view()
            .flex_row()
            .items_center()
            .gap(scale::gap)
            .child(when(
                move || !enabled(),
                move || {
                    scale::Type::Supporting
                        .apply("沿用默认值")
                        .text_color(move || p().muted)
                },
            ))
            .child(toggle);
        rows = rows
            .child(setting_row(p, name, control).flush().divided(true))
            .child(
                view().pb(scale::gap).child(
                    NumericField::new(slider_id, caption, RANGE, " ms")
                        .disabled(move || paused || !enabled())
                        .render(
                            p,
                            move || duration.get().unwrap_or_else(|| default_ms.get()),
                            move |v| duration.set(Some(v)),
                        ),
                ),
            );
    }
    chrome::page_frame(p).child(
        scroll().size_full().child(
            view().w_full().items_center().child(
                chrome::page_column().py(scale::page_inset).child(
                    view()
                        .w_full()
                        .max_w(px(scale::PROSE))
                        .gap(scale::section_gap)
                        .child(chrome::page_header(
                            p,
                            "窗口过渡",
                            if paused {
                                "当前主题已关闭窗口过渡，已设置的时长会保留。"
                            } else {
                                "关闭单独设置后，动画恢复默认时长。"
                            },
                        ))
                        .child(
                            list::section(p, "默认时长").child(
                                NumericField::new("animation-ms", "默认时长", RANGE, " ms")
                                    .disabled(move || paused)
                                    .render(
                                        p,
                                        move || default_ms.get(),
                                        move |v| default_ms.set(v),
                                    ),
                            ),
                        )
                        .child(list::section(p, "单独设置").child(rows)),
                ),
            ),
        ),
    )
}
