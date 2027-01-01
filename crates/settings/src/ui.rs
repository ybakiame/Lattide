use ::ui::{
    SurfacePalette,
    button::button as ui_button,
    chrome, icon,
    input::input as ui_input,
    operator_palette, operator_palette_pair,
    scale::{self, space},
    scaled_text,
};
pub use ::ui::{
    setting::{
        numeric_row_named, option_button, option_button_named, option_group, section_card,
        setting_row,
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

pub fn apply_interface(config: &lattide_config::Config, settings: bool) {
    use ::ui::scale::{Density, VisualStyle};
    let prefs = &config.interface;
    global::<VisualStyle>().set(VisualStyle::from_id(&prefs.style).unwrap_or(VisualStyle::Soft));
    global::<Density>().set(Density::from_id(&prefs.density).unwrap_or(Density::Compact));
    if settings {
        global::<::ui::TextScale>().set(::ui::TextScale(f32::from(prefs.text_percent) / 100.));
    }
    let theme = config.appearance();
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
            let step = global::<crate::popup::volume::WheelStep>();
            let next = lattide_desktop_shell::widget::volume_step(&c);
            if step.get_untracked().0 != next {
                step.set(crate::popup::volume::WheelStep(next));
            }
            apply_interface(&c, false);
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

pub fn named_button(
    label: &'static str,
    id: &'static str,
    selected: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    labelled_button(label, id, label, selected, press)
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

pub fn preview_frame() -> nsh_core::element::View {
    view()
        .rounded_xl()
        .border_1()
        .border_color(move || palette().hairline)
        .bg(move || palette().tinted(palette().primary))
        .overflow_hidden()
}

pub fn settings_page<T: Copy + PartialEq + 'static, const N: usize>(
    title: &'static str,
    active: Signal<T>,
    tabs: [(T, &'static str, &'static str); N],
    content: impl Fn(T) -> AnyElement + 'static,
) -> impl IntoElement {
    settings_frame()
        .child(settings_header(title, active, tabs))
        .child(dynamic(move || {
            let tab = active.get();
            settings_scroll(untracked(|| content(tab)))
        }))
}

pub fn settings_frame() -> nsh_core::element::View {
    view().flex_1().min_h_0().w_full().items_center()
}

pub fn settings_scroll(body: impl IntoElement) -> impl IntoElement {
    scroll().flex_1().min_h_0().w_full().child(
        view().w_full().items_center().child(
            chrome::page_column()
                .pt(px(space::XS))
                .pb(scale::page_inset)
                .child(body),
        ),
    )
}

pub fn settings_header<T: Copy + PartialEq + 'static, const N: usize>(
    title: &'static str,
    active: Signal<T>,
    tabs: [(T, &'static str, &'static str); N],
) -> impl IntoElement {
    let mut strip = chrome::segmented_bar(move || title.into(), palette, scale::radius);
    for (target, id, label) in tabs {
        strip = strip.child(
            chrome::segmented_tab(
                move || label.into(),
                move || active.get() == target,
                move || active.set(target),
                palette,
                scale::radius,
            )
            .test_id(id),
        );
    }
    chrome::page_column()
        .flex_shrink_0()
        .pt(scale::field_gap)
        .pb(scale::gap)
        .child(chrome::page_toolbar(palette, title, strip))
}

pub fn track_dialog() {
    if let Some(EditorOpen(active)) = use_context::<EditorOpen>() {
        active.set(true);
        cleanup(move || active.set(false));
    }
}

#[derive(Clone, Copy)]
pub struct EditorOpen(pub Signal<bool>);

pub fn menu_action(
    id: &'static str,
    label: &'static str,
    disabled: impl Fn() -> bool + Copy + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    nsh_base::menu_item()
        .test_id(id)
        .accessibility_label(label)
        .disabled(disabled)
        .rounded_md()
        .px_3()
        .py_2()
        .hover(move |s| s.bg(move || palette().inset))
        .focus(move |s| s.bg(move || palette().tinted(palette().primary)))
        .child(text(label).text_size(scaled_text(14.)).text_color(move || {
            if disabled() {
                palette().muted.opacity(0.65)
            } else {
                palette().text
            }
        }))
        .on_select(press)
}

pub fn section(label: &'static str) -> ::ui::setting::SectionCard<fn() -> SurfacePalette> {
    section_card(palette, label)
}

pub fn section_note(
    id: &'static str,
    caption: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    view()
        .test_id(id)
        .border_t_1()
        .border_color(move || palette().hairline)
        .px_5()
        .py_3p5()
        .child(
            text(caption)
                .text_size(scaled_text(13.))
                .text_color(move || palette().muted),
        )
}

pub fn form_field(
    id: &'static str,
    label: &'static str,
    help: Option<&'static str>,
    value: impl Fn() -> String + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    use ::ui::form::{FieldNote, aligned_row};
    let mut control = ui_input(palette, label)
        .auto_correct(false)
        .test_id(id)
        .value(value)
        .on_change(change);
    if let Some(note) = help {
        control = control.description(move || note.into());
    }
    view()
        .max_w(px(scale::FORM))
        .px(scale::field_gap)
        .pb(scale::field_gap)
        .child(aligned_row(
            palette,
            label,
            || None,
            control,
            move || help.map(|h| FieldNote::Help(h.into())),
        ))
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

pub fn brand_icon(source: &'static str, size: f32) -> impl IntoElement {
    view()
        .size(px(size))
        .flex_shrink_0()
        .accessibility_elements_hidden(true)
        .child(svg(nsh_core::element::ImageSrc::svg_markup(source)).size(px(size)))
}

pub fn title_bar(label: &'static str) -> impl IntoElement {
    use ::ui::title_bar::{Labels, title_bar};
    let title = view()
        .flex_row()
        .min_w_0()
        .items_center()
        .gap_2p5()
        .child(brand_icon(
            include_str!("../../../assets/brand/lattide-20.svg"),
            20.,
        ))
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
                Label::Hex => "十六进制色值",
                Label::InvalidHex => "请输入六位色值，例如 #76DACC",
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

pub fn widget_icon_item(name: &str) -> nsh_base::SelectItem {
    use lattide_config::WIDGET_ICONS;
    const LABELS: [&str; WIDGET_ICONS.len()] = [
        "时钟",
        "日历",
        "处理器",
        "内存",
        "音量",
        "音乐",
        "图层",
        "窗口",
        "活动",
        "电池",
        "云",
        "星标",
        "终端",
        "设置",
        "对勾",
        "固定",
        "上一曲",
        "播放",
        "暂停",
        "下一曲",
        "无线网络",
        "蓝牙",
        "扬声器",
        "耳机",
        "麦克风",
        "静音",
        "搜索",
        "向下",
        "向右",
        "刷新",
        "电源",
        "更多",
    ];
    let title = WIDGET_ICONS
        .iter()
        .position(|&key| key == name)
        .map(|i| LABELS[i]);
    nsh_base::SelectItem::new(name.to_owned(), title.unwrap_or(name).to_owned())
}

pub fn widget_icon_preview(name: &str) -> AnyElement {
    icon::symbol(crate::popup::custom::symbol(name), 18.)
}

/// A controlled Windows dropdown, using NSH for focus, typeahead and dismissal.
pub fn choice(
    id: &'static str,
    label: &'static str,
    items: impl Fn() -> Vec<nsh_base::SelectItem> + 'static,
    current: impl Fn() -> String + Copy + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    ::ui::form::Choice::new(id, label)
        .placeholder("请选择")
        .stable_keys()
        .render(palette, items, current, change)
}

fn script_completions() -> Vec<::ui::code_editor::CodeCompletion> {
    use ::ui::code_editor::CodeCompletion as Entry;
    let mut entries = vec![
        Entry::new("event", "当前事件名，与 data.event 相同"),
        Entry::new("data", "本次事件的组件数据"),
        Entry::new("state", "本实例在事件之间保留的 JSON 对象"),
        Entry::snippet(
            "return",
            "return { text: ${1:data.clock}, visible: ${2:true} };$0",
            "返回组件文本与可见状态",
        ),
        Entry::snippet(
            "if",
            "if (event === '${1:click}') {\n  ${2:state.count = (state.count || 0) + 1;}\n}$0",
            "响应组件事件",
        ),
    ];
    entries.extend(
        [
            ("init", "首次运行"),
            ("tick", "定时刷新"),
            ("click", "主键单击"),
            ("right", "右键单击"),
            ("middle", "中键单击"),
            ("scroll_up", "滚轮向上"),
            ("scroll_down", "滚轮向下"),
            ("button", "面板按钮，编号见 data.button"),
        ]
        .map(|(name, note)| Entry::new(name, note)),
    );
    entries.extend(
        [
            ("name", "组件名"),
            ("value", "数据源值"),
            ("detail", "数据详情"),
            ("percent", "进度值或 null"),
            ("settings", "实例参数，按声明的键读取"),
            ("status", "数据状态"),
            ("state", "是否处于切换状态"),
            ("workspace", "当前工作区编号"),
            ("windows", "窗口数量"),
            ("clock", "时钟文本"),
            ("time", "含秒的时间"),
            ("date", "日期"),
            ("cpu", "处理器使用率"),
            ("memory", "内存使用率"),
            ("title", "当前窗口标题"),
            ("volume", "音量"),
            ("build", "构建状态"),
            ("media", "媒体信息"),
            ("event", "当前事件名"),
            ("button", "面板按钮编号，从 1 开始"),
        ]
        .map(|(name, note)| Entry::new(format!("data.{name}"), note)),
    );
    entries.extend(
        [
            ("text", "返回文本，供 {script} 显示"),
            ("detail", "返回详情文本"),
            ("percent", "返回 0 到 100 的整数进度"),
            ("foreground", "返回文字颜色 #RRGGBB"),
            ("background", "返回背景颜色 #RRGGBB"),
            ("visible", "返回 true 显示或 false 隐藏组件"),
            ("action", "仅在当前事件未绑定动作时请求动作"),
        ]
        .map(|(name, note)| Entry::new(name, note)),
    );
    entries
}

pub fn javascript_editor(
    value: impl Fn() -> String + 'static,
    change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    use ::ui::code_editor::{CodeEditor, CodeLabels, CodeLanguage, sync_syntax_palette};
    sync_syntax_palette(palette);
    CodeEditor::new(
        "custom-script",
        "组件 JavaScript 函数体",
        CodeLanguage::JavaScript,
        palette,
    )
    .labels(CodeLabels::ZH_CN)
    .completions(script_completions())
    .render(value, change)
}

pub(crate) fn motion_switch(
    draft: Signal<lattide_config::Config>,
    id: &'static str,
) -> impl IntoElement {
    switch(
        palette,
        || "窗口动效".into(),
        move || draft.with(|c| c.window_motion),
        || false,
        move |v| draft.update(|c| c.window_motion = v),
    )
    .test_id(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[component]
    fn ContrastGroup() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("contrast")
            .content(|| {
                let colors = nsh_ui_palette::operator::ThemeId::default().colors(&Default::default(), true, true);
                global::<ActiveTheme>().set(ActiveTheme(DesktopAppearance::default(), operator_palette(&colors)));
                crate::popup::custom::project(
                    || serde_json::from_value(serde_json::json!([
                        {"kind":"column","fill":"panel","layout":{"focusWithinFill":"accent","hoverFill":"inset"},"children":[
                            {"kind":"text","text":"对比度","tone":"muted"},
                            {"kind":"button","id":"pick","text":"选择"}
                        ]},
                        {"kind":"button","id":"leave","text":"退出"}
                    ])).unwrap(),
                    None, false, |_| panic!("focus must not submit a command"),
                )
            })
            .into_element()
    }

    #[test]
    fn high_contrast_group_preserves_text_on_hover_and_focus() -> Result<(), String> {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ContrastGroup>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.environment.reduce_motion = true;
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        let group = "id:widget-interactive-group";
        app.wait_for(group)?;
        let bg = |a: &nsh_testing::Headless| -> Result<_, String> {
            Ok(a.screen().view_style(group)?.unwrap().background_color)
        };
        let base = bg(&app)?;
        let ink = app.screen().span_style("text:对比度")?.color;
        assert_eq!(ink, rgb(0xffffff).to_packed());
        assert_eq!(base, Some(0x000000ff));
        app.hover("id:widget-action-pick")?;
        assert_eq!(base, bg(&app)?);
        assert_eq!(ink, app.screen().span_style("text:对比度")?.color);
        app.hover("id:widget-action-leave")?;
        app.press_key("tab")?;
        assert_ne!(base, bg(&app)?);
        assert_eq!(ink, app.screen().span_style("text:对比度")?.color);
        app.press_key("tab")?;
        assert_eq!(base, bg(&app)?);
        Ok(())
    }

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
                let source = signal("first\nsecond\nreturn".to_owned());
                view()
                    .child(javascript_editor(
                        move || source.get(),
                        move |value| source.set(value.into()),
                    ))
                    .child(text(move || format!("draft {:?}", source.get())))
                    .child(named_button(
                        "深色",
                        "script-dark",
                        || false,
                        move || pin(true),
                    ))
            })
            .into_element()
    }
    fn start_script_editor() -> nsh_testing::Headless {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<ScriptEditor>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.environment.color_scheme = nsh_core::platform::ColorScheme::Dark;
        cfg.viewport = Size::new(px(380.), px(400.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for_within("second", std::time::Duration::from_secs(2))
            .unwrap();
        app
    }
    #[test]
    fn script_uses_the_app_palette_even_when_windows_is_dark() {
        let mut app = start_script_editor();
        for dark in [false, true] {
            if dark {
                app.press("id:script-dark").unwrap();
            }
            let colors = lattide_desktop_shell::panel_colors(Default::default(), dark);
            app.wait_until(
                "keyword highlighted",
                std::time::Duration::from_secs(4),
                |screen| {
                    screen
                        .span_style("id:custom-script >> text:return")
                        .is_ok_and(|ink| ink.color.0 >> 8 == colors.accent)
                },
            )
            .unwrap();
            let screen = app.screen();
            let ink = |label| screen.span_style(label).unwrap().color.0 >> 8;
            assert_eq!(ink("id:custom-script >> text:first"), colors.text);
            assert_eq!(ink("id:custom-script >> text:second"), colors.text);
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
    #[test]
    fn script_shortcuts_complete_members_and_search_the_controlled_document() {
        let mut app = start_script_editor();
        let id = "id:custom-script";
        app.type_text(id, "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text(id, "data.cl").unwrap();
        app.wait_for("时钟文本").unwrap();
        app.press_key("escape").unwrap();
        app.press_key("ctrl+space").unwrap();
        app.wait_for("时钟文本").unwrap();
        app.press_key("tab").unwrap();
        app.wait_for("draft \"data.clock\"").unwrap();
        app.press_key("ctrl+f").unwrap();
        for c in ["c", "l", "o", "c", "k"] {
            app.press_key(c).unwrap();
        }
        assert_eq!(
            app.screen().input_field_text("id:custom-script-find"),
            Ok(Some("clock"))
        );
        app.press("id:custom-script-next").unwrap();
        app.wait_for("1/1").unwrap();
        app.press("id:custom-script-previous").unwrap();
        app.wait_for("1/1").unwrap();
    }
    #[test]
    fn script_search_closes_and_returns_focus_to_completion() {
        let mut app = start_script_editor();
        app.type_text("id:custom-script", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:custom-script", "data.b").unwrap();
        app.press_key("ctrl+f").unwrap();
        app.wait_for("id:custom-script-find").unwrap();
        app.press_key("escape").unwrap();
        assert!(!app.screen().matches("id:custom-script-find").unwrap());
        app.press_key("alt+/").unwrap();
        app.wait_for("面板按钮编号，从 1 开始").unwrap();
    }
    #[test]
    fn script_snippet_accepts_chinese_in_the_first_placeholder() {
        let mut app = start_script_editor();
        let id = "id:custom-script";
        app.type_text(id, "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text(id, "ret").unwrap();
        app.wait_for("返回组件文本与可见状态").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("draft \"return { text: data.clock, visible: true };\"")
            .unwrap();
        app.compose(id, "shijian").unwrap();
        app.wait_for("draft \"return { text: data.clock, visible: true };\"")
            .unwrap();
        app.compose(id, "时间").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("draft \"return { text: 时间, visible: true };\"")
            .unwrap();
    }
    #[component]
    fn TsxTestEditor() -> impl IntoElement {
        use ::ui::code_editor::{
            CodeCompletion, CodeDiagnostic, CodeEditor, CodeLabels, CodeLanguage,
        };
        nsh_core::element::desktop::window()
            .id("tsx-editor")
            .content(|| {
                ::ui::code_editor::sync_syntax_palette(palette);
                let source = signal("return <Label>\n🙂时!\n</Label>".to_string());
                view()
                    .child(
                        CodeEditor::new("tsx-source", "组件源码", CodeLanguage::Tsx, palette)
                            .labels(CodeLabels::ZH_CN)
                            .height(184.)
                            .completions(vec![CodeCompletion::snippet(
                                "Row",
                                "<Row>$0</Row>",
                                "横向布局",
                            )])
                            .diagnostics(move || {
                                if source.with(|s| s.contains('!')) {
                                    vec![CodeDiagnostic::error(2, 4, "不支持此字符")]
                                } else {
                                    vec![]
                                }
                            })
                            .render(move || source.get(), move |v| source.set(v.into())),
                    )
                    .child(text(move || format!("draft {:?}", source.get())))
            })
            .into_element()
    }
    #[test]
    fn tsx_diagnostic_focuses_the_utf16_column_and_tag_snippet_keeps_one_bracket() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<TsxTestEditor>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.environment.color_scheme = nsh_core::platform::ColorScheme::Light;
        cfg.viewport = Size::new(px(500.), px(400.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("id:tsx-source-problem-0").unwrap();
        let accent = lattide_desktop_shell::panel_colors(Default::default(), false).accent;
        app.wait_until(
            "TSX keyword highlighted",
            std::time::Duration::from_secs(4),
            |screen| {
                screen
                    .span_style("id:tsx-source >> text:return")
                    .is_ok_and(|ink| ink.color.0 >> 8 == accent)
            },
        )
        .unwrap();
        app.press("id:tsx-source-problem-0").unwrap();
        app.press_key("delete").unwrap();
        app.wait_for(r#"draft "return <Label>\n🙂时\n</Label>""#)
            .unwrap();
        app.wait_for_gone("id:tsx-source-problem-0", std::time::Duration::from_secs(1))
            .unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:tsx-source", "<Ro").unwrap();
        app.wait_for("横向布局").unwrap();
        app.press_key("tab").unwrap();
        app.wait_for("draft \"<Row></Row>\"").unwrap();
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
