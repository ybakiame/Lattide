use ::ui::{SurfacePalette, icon, motion, operator_palette, operator_palette_pair, scaled_text};
pub use ::ui::{
    setting::{
        numeric_row, option_button, option_button_named, option_group, section_card, setting_row,
    },
    switch::switch,
};
use nsh_core::prelude::*;
use nsh_ui_palette::operator::ThemeId;

// The desktop dimming layer is black in both themes.
pub fn preview_shade() -> AdaptiveColor {
    AdaptiveColor::rgb(0, 0)
}
pub fn preview_foreground(dim: u8) -> AdaptiveColor {
    if dim >= 50 {
        AdaptiveColor::rgb(0xffffff, 0xffffff)
    } else {
        palette().text
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveTheme(pub lattide_config::Theme);

pub fn set_theme(theme: lattide_config::Theme) {
    global::<ActiveTheme>().set(ActiveTheme(theme));
}

pub fn load_theme() {
    if let Ok(src) = std::fs::read_to_string(lattide_config::path())
        && let Ok(c) = lattide_config::Config::parse(&src)
    {
        set_theme(c.theme);
    }
}

pub fn palette() -> SurfacePalette {
    let id = match global::<ActiveTheme>().get().0 {
        lattide_config::Theme::Minamo => ThemeId::Teal,
        lattide_config::Theme::Yunagi => ThemeId::Graphite,
    };
    let [l, d] = [false, true].map(|dark| id.colors(&Default::default(), dark, false));
    match std::env::var("LATTIDE_APPEARANCE").as_deref() {
        Ok("light") => operator_palette(&l),
        Ok("dark") => operator_palette(&d),
        _ => operator_palette_pair(&l, &d),
    }
}

pub fn page_header(title: &'static str, subtitle: &'static str) -> impl IntoElement {
    view()
        .gap_1p5()
        .pb_1()
        .child(
            text(title)
                .role(AccessibilityRole::Header)
                .text_size(scaled_text(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || palette().text),
        )
        .child(
            text(subtitle)
                .text_size(scaled_text(14.))
                .text_color(move || palette().muted),
        )
}

pub fn button(
    label: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    named_button(label, label, selected, press)
}

pub fn named_button(
    label: &'static str,
    id: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    labelled_button(label, id, id, selected, press)
}

pub fn labelled_button(
    label: &'static str,
    id: &'static str,
    name: impl Into<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let name = name.into();
    let fill = move || {
        let p = palette();
        if selected() { p.primary } else { p.inset }
    };
    nsh_base::button()
        .test_id(id)
        .accessibility_label(move || Some(name.clone()))
        .selected(selected)
        .rounded_lg()
        .h(px(36.))
        .px_4()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(move || {
            let p = palette();
            if selected() { p.primary } else { p.hairline }
        })
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || palette().hover(fill())))
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            text(label)
                .text_size(scaled_text(14.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = palette();
                    if selected() { p.on_primary } else { p.text }
                }),
        )
        .on_press(press)
}

pub fn danger_button(label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    nsh_base::button()
        .test_id(label)
        .accessibility_label(move || Some(label.into()))
        .rounded_lg()
        .h(px(36.))
        .px_4()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(move || palette().danger.opacity(0.35))
        .bg(move || palette().danger.opacity(0.08))
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || palette().danger.opacity(0.18)))
        .active(move |s| s.bg(move || palette().danger.opacity(0.28)))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().danger))
        .child(
            text(label)
                .text_size(scaled_text(14.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || palette().danger),
        )
        .on_press(press)
}

pub fn nav_button(
    label: &'static str,
    glyph_path: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let fill = move || {
        let p = palette();
        if selected() {
            p.tinted(p.primary)
        } else {
            p.sidebar.opacity(0.)
        }
    };
    nsh_base::button()
        .test_id(label)
        .accessibility_label(move || Some(label.into()))
        .selected(selected)
        .w_full()
        .h(px(40.))
        .px_3p5()
        .rounded_lg()
        .flex_row()
        .items_center()
        .gap_3()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| {
            s.bg(move || {
                let p = palette();
                if selected() {
                    p.tinted(p.primary)
                } else {
                    p.hover(p.sidebar)
                }
            })
        })
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            view()
                .text_color(move || {
                    let p = palette();
                    if selected() { p.primary } else { p.muted }
                })
                .child(icon::glyph(glyph_path, 18.)),
        )
        .child(
            text(label)
                .text_size(scaled_text(15.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    let p = palette();
                    if selected() { p.text } else { p.muted }
                }),
        )
        .on_press(press)
}

pub fn color_field(
    label: &'static str,
    value: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let valid = move || {
        let s = value();
        s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
    };
    let swatch = view()
        .size(px(22.))
        .rounded_full()
        .border_1()
        .border_color(move || palette().border)
        .bg(move || {
            if !valid() {
                return palette().error;
            }
            let c = u32::from_str_radix(&value()[1..], 16).unwrap();
            AdaptiveColor::rgb(c, c)
        });
    let field = nsh_base::input()
        .label(move || SharedString::from(label))
        .value(value)
        .on_change(move |v: &str| change(v))
        .w(px(116.))
        .h(px(38.))
        .px_3()
        .rounded_lg()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || {
            let p = palette();
            if valid() { p.border } else { p.error }
        })
        .focus(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .font_family("monospace")
        .text_color(move || palette().text)
        .text_size(scaled_text(14.5));
    setting_row(
        palette,
        label,
        view()
            .flex_row()
            .items_center()
            .gap_3()
            .child(swatch)
            .child(field),
    )
    .divided(true)
}

pub fn section(label: &'static str) -> ::ui::setting::SectionCard<fn() -> SurfacePalette> {
    section_card(palette, label)
}

pub fn field(
    id: &'static str,
    label: &'static str,
    value: impl Fn() -> String + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    nsh_base::input()
        .test_id(id)
        .label(move || SharedString::from(label))
        .value(value)
        .on_change(move |s: &str| change(s))
        .h(px(38.))
        .w(px(260.))
        .px_3()
        .rounded_lg()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || palette().border)
        .focus(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .text_color(move || palette().text)
        .text_size(scaled_text(14.5))
}

pub fn title_bar(label: &'static str) -> impl IntoElement {
    use ::ui::title_bar::{Labels, title_bar};
    let title = view()
        .flex_row()
        .min_w_0()
        .items_center()
        .gap_2p5()
        .child(
            view()
                .text_color(move || palette().primary)
                .child(icon::glyph(icon::icons::COLUMNS, 20.)),
        )
        .child(
            text("Lattide")
                .text_size(scaled_text(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || palette().text),
        )
        .child(
            text(label)
                .text_size(scaled_text(14.))
                .text_color(move || palette().muted)
                .truncate(),
        );
    view()
        .flex_shrink_0()
        .border_b_1()
        .border_color(move || palette().hairline)
        .child(title_bar(palette, Labels::ZH_CN, title, view()))
}

pub fn key_row(
    id: String,
    title: String,
    selected: impl Fn() -> bool + Copy + 'static,
    keys: impl Fn() -> Option<Vec<String>> + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    use ::ui::keycap::{KeycapColors, keycap_parts};
    let fill = move || {
        let p = palette();
        if selected() {
            p.tinted(p.primary)
        } else {
            p.panel
        }
    };
    let spoken = title.clone();
    nsh_base::button()
        .test_id(&id)
        .accessibility_label(move || {
            Some(
                format!(
                    "{} {}",
                    spoken,
                    keys().map_or("未注册".into(), |v| v.join("+"))
                )
                .into(),
            )
        })
        .selected(selected)
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3p5()
        .h(px(38.))
        .rounded_lg()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || palette().hover(fill())))
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            text(title)
                .text_size(scaled_text(14.5))
                .text_color(move || palette().text),
        )
        .child(dynamic(move || match keys() {
            Some(parts) => keycap_parts(
                parts,
                move || {
                    let p = palette();
                    KeycapColors {
                        bg: p.raised,
                        border: p.border,
                        text: p.text,
                    }
                },
                || px(5.).into(),
            ),
            None => text("未注册")
                .text_size(scaled_text(13.5))
                .text_color(move || palette().error)
                .into_element(),
        }))
        .on_press(press)
}
