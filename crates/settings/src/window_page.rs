use crate::{preview, rules, ui::*};
use nhwm_config::{Backdrop, Config};
use nsh_core::prelude::*;

pub fn page(draft: Signal<Config>, index: Signal<rules::Scope>) -> impl IntoElement {
    macro_rules! number {
        ($label:literal,$lo:literal,$hi:literal,$step:literal,$unit:literal,$item:ident) => {
            numeric_row(
                palette,
                $label,
                ($lo, $hi, $step),
                $unit,
                move || draft.with(|c| c.$item as f64),
                move |n| draft.update(|c| c.$item = n as _),
            )
        };
    }
    let scoped = move || draft.with(|c| index.get().values(c).1);
    macro_rules! assign {
        ($key:ident,$v:expr) => {
            draft.update(|c| {
                if index.get() != rules::Scope::Global {
                    if let Some(r) = index.get().style(c) {
                        r.$key = Some($v);
                    }
                } else {
                    c.effects.$key = $v
                }
            })
        };
    }
    macro_rules! effect {
        ($label:literal,$lo:literal,$hi:literal,$step:literal,$unit:literal,$key:ident) => {
            numeric_row(
                palette,
                $label,
                ($lo, $hi, $step),
                $unit,
                move || scoped().$key as f64,
                move |n| assign!($key, n as _),
            )
        };
    }
    let choices = |focused: bool| {
        let material = |name, b| {
            let id = match (focused, b) {
                (true, Backdrop::Off) => "聚焦关闭",
                (true, Backdrop::Mica) => "聚焦云母",
                (true, Backdrop::Acrylic) => "聚焦磨砂",
                (false, Backdrop::Off) => "失焦关闭",
                (false, Backdrop::Mica) => "失焦云母",
                (false, Backdrop::Acrylic) => "失焦磨砂",
            };
            named_button(
                name,
                id,
                move || scoped().material(focused) == b,
                move || {
                    draft.update(|c| {
                        let (active, inactive) = if index.get() == rules::Scope::Global {
                            (
                                &mut c.effects.active_backdrop,
                                &mut c.effects.inactive_backdrop,
                            )
                        } else if let Some(r) = index.get().style(c) {
                            (&mut r.active_backdrop, &mut r.inactive_backdrop)
                        } else {
                            return;
                        };
                        *(if focused { active } else { inactive }) = Some(b);
                    })
                },
            )
        };
        view()
            .flex_row()
            .gap_1()
            .child(material("关闭", Backdrop::Off))
            .child(material("云母", Backdrop::Mica))
            .child(material("磨砂", Backdrop::Acrylic))
    };
    let enabled = switch(
        palette,
        || "启用效果".into(),
        move || scoped().enabled,
        || false,
        move |v| assign!(enabled, v),
    )
    .test_id("effects");
    let visuals = section("窗口效果")
        .style_when(
            move || {
                draft.with(|c| match index.get() {
                    rules::Scope::Global => false,
                    rules::Scope::Group(i) => i >= c.groups.len(),
                    rules::Scope::App(i) => i >= c.rules.len(),
                })
            },
            |s| s.hidden(),
        )
        .child(
            setting_row(palette, "启用效果", enabled)
                .help("关闭后仍可平铺窗口")
                .divided(true),
        )
        .child(setting_row(palette, "聚焦材质", choices(true)).divided(true))
        .child(setting_row(palette, "失焦材质", choices(false)).divided(true))
        .child(effect!("聚焦不透明度", 20., 100., 1., "%", active))
        .child(effect!("失焦不透明度", 20., 100., 1., "%", inactive))
        .child(effect!("失焦暗化", 0., 80., 1., "%", dim))
        .child(
            setting_row(
                palette,
                "标题栏兼容模式",
                switch(
                    palette,
                    || "标题栏兼容模式".into(),
                    move || scoped().caption_compat,
                    || false,
                    move |v| assign!(caption_compat, v),
                )
                .test_id("caption-compat"),
            )
            .help("使用系统圆角，避免标题栏遮挡标签页。记事本和资源管理器默认开启。")
            .divided(true),
        )
        .child(
            view()
                .style_when(move || scoped().caption_compat, |s| s.hidden())
                .child(effect!("窗口圆角", 0., 32., 1., " px", corner_radius)),
        )
        .child(effect!("过渡时长", 0., 1000., 5., " ms", animation_ms))
        .child(color_field(
            "聚焦边框",
            move || scoped().active_border,
            move |s| assign!(active_border, s.into()),
        ))
        .child(color_field(
            "失焦边框",
            move || scoped().inactive_border,
            move |s| assign!(inactive_border, s.into()),
        ));
    let layout = section("滚动平铺")
        .style_when(move || index.get() != rules::Scope::Global, |s| s.hidden())
        .child(number!("默认列宽", 20., 100., 1., "%", column_width))
        .child(number!("窗口间距", 0., 64., 1., " px", gap));
    view()
        .flex_1()
        .min_h_0()
        .child(preview::preview(draft, index))
        .child(
            scroll().flex_1().min_h_0().child(
                view()
                    .px_5()
                    .pt_3()
                    .gap_4()
                    .pb_3()
                    .child(rules::controls(draft, index))
                    .child(visuals)
                    .child(layout),
            ),
        )
}
