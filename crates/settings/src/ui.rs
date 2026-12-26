use ::ui::{
    SurfacePalette,
    button::{ButtonVariant, button as ui_button, nav_button as ui_nav_button},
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
use lattide_config::Appearance as DesktopAppearance;
use nsh_core::prelude::*;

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

#[derive(Clone, Copy)]
struct ActiveTheme(DesktopAppearance, SurfacePalette);
impl Default for ActiveTheme {
    fn default() -> Self {
        resolve(Default::default())
    }
}
fn resolve(theme: DesktopAppearance) -> ActiveTheme {
    let [l, d] = [false, true].map(|dark| lattide_desktop_shell::panel_colors(theme, dark));
    ActiveTheme(
        theme,
        match std::env::var("LATTIDE_APPEARANCE").as_deref() {
            Ok("light") => operator_palette(&l),
            Ok("dark") => operator_palette(&d),
            _ => operator_palette_pair(&l, &d),
        },
    )
}

pub fn set_theme(theme: DesktopAppearance) {
    let current = global::<ActiveTheme>();
    if untracked(|| current.get().0) != theme {
        current.set(resolve(theme));
    }
}

pub fn load_theme() {
    watch_config(|_| {});
}

pub fn watch_config(loaded: impl Fn(&lattide_config::Config) + 'static) {
    // Independent panels may stay open across saves. Only reparse changed files,
    // and leave the editor itself on its unsaved preview.
    let path = lattide_config::path();
    let stamp = stored(None);
    let refresh = move || {
        let Ok(meta) = path.metadata() else { return };
        let key = Some((meta.modified().ok(), meta.len()));
        if stamp.replace(key) == key {
            return;
        }
        if let Ok(src) = std::fs::read_to_string(&path)
            && let Ok(c) = lattide_config::Config::parse(&src)
        {
            loaded(&c);
            set_theme(c.appearance());
            let panels = global::<lattide_config::PanelSettings>();
            if panels.get_untracked() != c.panels {
                panels.set(c.panels);
            }
        }
    };
    refresh();
    set_interval(std::time::Duration::from_secs(1), refresh);
}

pub fn palette() -> SurfacePalette {
    global::<ActiveTheme>().get().1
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
        .auto_correct(false)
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

/// Keep page keys and buttons on the same selection path in both search panels.
pub fn page_controls(
    selected: Signal<usize>,
    count: impl Fn() -> usize + Copy + 'static,
    size: impl Fn() -> usize + Copy + 'static,
    [previous, next]: [&'static str; 2],
) -> impl IntoElement {
    let step = move |delta| {
        selected.update(|i| {
            *i = i
                .saturating_add_signed(delta)
                .min(count().saturating_sub(1))
        })
    };
    let page = move || size() as isize;
    // The single-line query keeps focus while the list handles vertical navigation.
    let keys = KeyOptions {
        when: nsh_core::keymap::When::Always,
        repeat: true,
        ..Default::default()
    };
    on_key_with("down", keys, move |_| step(1));
    on_key_with("up", keys, move |_| step(-1));
    on_key_with("pagedown", keys, move |_| step(page()));
    on_key_with("pageup", keys, move |_| step(-page()));
    when(
        move || count() > size(),
        move || {
            view()
                .flex_row()
                .gap_2()
                .child(labelled_button(
                    "上一页",
                    previous,
                    "上一页",
                    || false,
                    move || step(-page()),
                ))
                .child(labelled_button(
                    "下一页",
                    next,
                    "下一页",
                    || false,
                    move || step(page()),
                ))
        },
    )
}

pub fn color_labels() -> ::ui::picker::ColorLabels {
    ::ui::picker::ColorLabels {
        channel: |key| {
            use ::ui::picker::Label;
            match key {
                Label::Area => "饱和度与亮度",
                Label::Lightness => "明度",
                Label::Chroma => "彩度",
                Label::Hue => "色相",
            }
            .into()
        },
        presets: &[
            (0x76DACC, "水绿"),
            (0x60A5FA, "天蓝"),
            (0xA78BFA, "紫罗兰"),
            (0xFB7185, "玫红"),
            (0xFBBF24, "琥珀"),
            (0xF8FAFC, "雪白"),
            (0x94A3B8, "蓝灰"),
            (0x414855, "深灰"),
        ],
        cancel: "取消",
        confirm: "确定",
    }
}

/// A controlled Windows dropdown, using NSH for focus, typeahead and dismissal.
pub fn choice(
    id: &'static str,
    label: &'static str,
    items: impl Fn() -> Vec<nsh_base::SelectItem> + 'static,
    current: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let items = computed(items);
    let title = move || {
        let key = current();
        items.with(|list| {
            list.iter()
                .find(|item| item.value.as_ref() == key)
                .map(|item| item.title.clone())
                .unwrap_or_else(|| "请选择".into())
        })
    };
    nsh_base::select()
        .accessibility_label(label)
        .items(move || items.get())
        .value(move || Some(SharedString::from(current())))
        .on_change(move |v: &Option<SharedString>| {
            if let Some(v) = v {
                change(v);
            }
        })
        .offset(px(4.))
        .popup_style(|s| {
            s.p_1()
                .rounded_lg()
                .border_1()
                .border_color(move || palette().border)
                .bg(move || palette().panel)
                .shadow_md()
        })
        .item_class("rounded-md focus:bg-accent selected:font-semibold disabled:opacity-50")
        .render_item(move |entry: &nsh_base::SelectEntry| {
            view()
                .px_3()
                .py_2()
                .test_id(&format!("{id}-{}", entry.value))
                .child(
                    text(entry.title.clone())
                        .truncate()
                        .text_size(scaled_text(14.))
                        .text_color(move || palette().text),
                )
        })
        .trigger(
            view()
                .test_id(id)
                .h(px(38.))
                .w(px(228.))
                .px_3()
                .gap_2()
                .flex_row()
                .items_center()
                .rounded_lg()
                .border_1()
                .border_color(move || palette().border)
                .bg(move || palette().inset)
                .hover(move |s| s.bg(move || palette().hover(palette().inset)))
                .active(move |s| s.bg(move || palette().press(palette().inset)))
                .focus_visible(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
                .child(
                    view().flex_1().min_w_0().child(
                        text(title)
                            .truncate()
                            .text_size(scaled_text(14.))
                            .text_color(move || palette().text),
                    ),
                )
                .child(
                    view()
                        .text_color(move || palette().muted)
                        .child(icon::glyph(icon::icons::CHEVRON_DOWN, 16.)),
                ),
        )
}

pub fn javascript_editor(
    value: impl Fn() -> String + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    // The app can pin a light palette while Windows and NSH are dark (or vice
    // versa). Editor draws its rows and gutter separately from the outer view.
    use nsh_base::{editor::EditorStyles, text_view::PartStyle};
    use nsh_core::element::StyleRefinement;
    let styles = move || {
        let p = palette();
        let ink = |c: AdaptiveColor| PartStyle(StyleRefinement::default().text_color(c).into());
        let fill = |c: AdaptiveColor| PartStyle(StyleRefinement::default().bg(c).into());
        let mut styles = EditorStyles::default();
        styles.line = Some(ink(p.text));
        styles.line_number = Some(ink(p.muted));
        styles.active_line_number = Some(ink(p.primary));
        styles.active_line = Some(fill(p.inset));
        styles.caret = Some(fill(p.text));
        styles.indent_guide = Some(fill(p.hairline));
        styles.selection = Some(fill(p.primary.opacity(0.22)));
        styles
    };
    nsh_base::editor()
        .test_id("custom-script")
        .accessibility_label("组件 JavaScript 函数体")
        .value(move || SharedString::from(value()))
        .language("javascript")
        .styles(styles)
        .highlighting(false)
        .text_color(move || palette().text)
        .bg(move || palette().panel)
        .border_1()
        .border_color(move || palette().border)
        .rounded_lg()
        .focus_within(move |s| s.ring(px(2.)).ring_color(move || palette().primary))
        .soft_wrap(true)
        .tab_size(2u32)
        .h(px(216.))
        .on_change(move |v: &SharedString| change(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[component]
    fn ScriptEditor() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("script-editor")
            .content(|| {
                let pin = |dark| {
                    let appearance = DesktopAppearance::default();
                    let colors = lattide_desktop_shell::panel_colors(appearance, dark);
                    global::<ActiveTheme>().set(ActiveTheme(appearance, operator_palette(&colors)));
                };
                pin(false);
                view()
                    .child(javascript_editor(|| "first\nsecond".into(), |_| {}))
                    .child(named_button(
                        "深色",
                        "script-dark",
                        || false,
                        move || pin(true),
                    ))
            })
            .into_element()
    }
    #[test]
    fn script_uses_the_app_palette_even_when_windows_is_dark() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ScriptEditor>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.environment.color_scheme = nsh_core::platform::ColorScheme::Dark;
        cfg.viewport = Size::new(px(380.), px(400.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for_within("second", std::time::Duration::from_secs(2))
            .unwrap();
        for dark in [false, true] {
            if dark {
                app.press("id:script-dark").unwrap();
            }
            let colors = lattide_desktop_shell::panel_colors(Default::default(), dark);
            let screen = app.screen();
            let ink = |label| screen.span_style(label).unwrap().color.0 >> 8;
            assert_eq!(ink("first"), colors.text);
            assert_eq!(ink("second"), colors.text);
            assert_eq!(ink("id:custom-script >> text:1"), colors.accent);
            assert_eq!(ink("id:custom-script >> text:2"), colors.muted);
            let fill = screen
                .view_style("id:custom-script")
                .unwrap()
                .unwrap()
                .background_color;
            assert_eq!(fill.map(|v| v >> 8), Some(colors.panel));
        }
    }
    #[component]
    fn SearchPager() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("pager")
            .content(|| {
                let selected = signal(0usize);
                view()
                    .child(
                        ui_input(palette, "查找")
                            .auto_correct(false)
                            .test_id("pager-query")
                            .auto_focus(true)
                            .on_change(|_: &str| {}),
                    )
                    .child(text(move || format!("row {}", selected.get())))
                    .child(page_controls(selected, || 8, || 3, ["prev", "next"]))
            })
            .into_element()
    }
    #[test]
    fn navigate_while_editing_search() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<SearchPager>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let wait = std::time::Duration::from_secs(1);
        app.wait_for_within("id:pager-query", wait).unwrap();
        app.type_text("id:pager-query", "code").unwrap();
        for (key, i) in [
            ("down", 1),
            ("pagedown", 4),
            ("up", 3),
            ("pageup", 0),
            ("up", 0),
        ] {
            app.press_key(key).unwrap();
            app.wait_for_within(&format!("row {i}"), wait).unwrap();
        }
    }
}
