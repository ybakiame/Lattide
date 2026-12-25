use ::ui::{SurfacePalette, motion, operator_palette, operator_palette_pair, scaled_text};
pub use ::ui::{
    setting::{numeric_row, setting_row},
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
        .rounded_md()
        .h(px(34.))
        .px_3()
        .items_center()
        .justify_center()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || palette().hover(fill())))
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(text(label).text_size(scaled_text(14.)).text_color(move || {
            let p = palette();
            if selected() { p.on_primary } else { p.text }
        }))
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
        .size(px(18.))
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
        .w(px(108.))
        .h(px(34.))
        .px_2()
        .rounded_md()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || {
            let p = palette();
            if valid() { p.border } else { p.error }
        })
        .focus(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .text_color(move || palette().text)
        .text_size(scaled_text(14.));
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
pub fn section(label: &'static str) -> nsh_core::element::View {
    view()
        .bg(move || palette().panel)
        .border_1()
        .border_color(move || palette().hairline)
        .rounded_lg()
        .child(
            text(label)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(scaled_text(14.))
                .text_color(move || palette().text)
                .px_4()
                .py_3(),
        )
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
        .h(px(34.))
        .w(px(240.))
        .px_2()
        .rounded_md()
        .bg(move || palette().inset)
        .border_1()
        .border_color(move || palette().border)
        .focus(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .text_color(move || palette().text)
        .text_size(scaled_text(14.))
}

pub fn title_bar(label: &'static str) -> impl IntoElement {
    use ::ui::{
        icon,
        title_bar::{Labels, title_bar},
    };
    let title = view()
        .flex_row()
        .min_w_0()
        .items_center()
        .gap_2()
        .child(
            view()
                .text_color(move || palette().primary)
                .child(icon::glyph(icon::icons::COLUMNS, 20.)),
        )
        .child(
            text("Lattide")
                .text_size(scaled_text(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || palette().text),
        )
        .child(
            text(label)
                .text_size(scaled_text(14.))
                .text_color(move || palette().muted)
                .truncate(),
        );
    title_bar(palette, Labels::ZH_CN, title, view())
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
        .flex_row()
        .items_center()
        .justify_between()
        .px_3()
        .h(px(31.))
        .rounded_md()
        .bg(fill)
        .transition_colors()
        .duration(|| motion::duration(motion::INSTANT_MS, reduce_motion()))
        .hover(move |s| s.bg(move || palette().hover(fill())))
        .active(move |s| s.bg(move || palette().press(fill())))
        .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .child(
            text(title)
                .text_size(scaled_text(14.))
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
                || px(4.).into(),
            ),
            None => text("未注册")
                .text_size(scaled_text(12.))
                .text_color(move || palette().error)
                .into_element(),
        }))
        .on_press(press)
}
