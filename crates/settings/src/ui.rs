use ::ui::{
    SurfacePalette,
    button::{ButtonVariant, button as ui_button, nav_button as ui_nav_button, surface_button},
    icon,
    input::input as ui_input,
    operator_palette, operator_palette_pair, scaled_text,
};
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
    ui_button(palette, label)
        .test_id(id)
        .spoken(name)
        .selected(selected)
        .on_press(press)
}

pub fn danger_button(label: &'static str, press: impl Fn() + 'static) -> impl IntoElement {
    ui_button(palette, label)
        .variant(ButtonVariant::Danger)
        .test_id(label)
        .on_press(press)
}

pub fn nav_button(
    label: &'static str,
    glyph_path: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    ui_nav_button(palette, label, glyph_path, selected, press)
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
    let field = ui_input(palette, label)
        .value(value)
        .invalid(move || !valid())
        .monospace()
        .width(116.)
        .on_change(change);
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
    ui_input(palette, label)
        .test_id(id)
        .value(value)
        .width(260.)
        .on_change(change)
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
    let spoken = title.clone();
    surface_button(palette)
        .test_id(id)
        .spoken(move || {
            format!(
                "{} {}",
                spoken,
                keys().map_or("未注册".into(), |v| v.join("+"))
            )
            .into()
        })
        .selected(selected)
        .height(38.)
        .padding(14., 0.)
        .justify_between()
        .fill(move || {
            let p = palette();
            if selected() {
                p.tinted(p.primary)
            } else {
                p.panel
            }
        })
        .border_color(move || {
            let p = palette();
            if selected() {
                p.primary.opacity(0.35)
            } else {
                p.panel.opacity(0.)
            }
        })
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
