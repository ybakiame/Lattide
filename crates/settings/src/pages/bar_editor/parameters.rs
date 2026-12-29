//! Translate validated widget declarations into shared desktop controls.
use super::*;
use ::ui::form::{Control, Field, Value, rows};
use lattide_config::{SettingType, WidgetSetting, WidgetValue};
use nsh_base::SelectItem;

fn field(setting: WidgetSetting) -> Field {
    use SettingType::*;
    let control = match setting.kind {
        Boolean => Control::Boolean,
        Number => Control::Number(
            setting.min.expect("validated minimum"),
            setting.max.expect("validated maximum"),
        ),
        Text => Control::Text,
        Color => Control::Color,
        Enum => Control::Select(
            setting
                .options
                .into_iter()
                .map(|key| SelectItem::new(key.clone(), key))
                .collect(),
        ),
        Icon => Control::Icons(
            setting
                .options
                .iter()
                .map(|key| widget_icon_item(key))
                .collect(),
            widget_icon_preview,
        ),
    };
    Field::new(setting.key, setting.label, control)
}

fn value(input: &WidgetValue) -> Value {
    match input {
        WidgetValue::Bool(v) => Value::Bool(*v),
        WidgetValue::Number(v) => Value::Number(*v),
        WidgetValue::Text(v) => Value::Text(v.clone()),
    }
}

fn widget_value(input: Value) -> WidgetValue {
    match input {
        Value::Bool(v) => WidgetValue::Bool(v),
        Value::Number(v) => WidgetValue::Number(v),
        Value::Text(v) => WidgetValue::Text(v),
    }
}

pub(super) fn card(draft: Signal<Config>, selected: Signal<Widget>) -> impl IntoElement {
    // A value edit must not remount the control owning keyboard focus.
    let schema = computed(move || {
        let widget = selected.get();
        (widget, draft.with(|c| c.widget_settings(widget)))
    });
    dynamic(move || {
        let (widget, fields) = schema.get();
        if fields.is_empty() {
            return None;
        }
        Some(untracked(move || {
            let values = computed(move || draft.with(|c| c.setting_values(widget)));
            let error = signal(String::new());
            section("组件设置")
                .trailing(labelled_button(
                    "恢复默认",
                    "widget-settings-reset",
                    if matches!(widget, Custom(_)) {
                        "恢复组件作者默认设置"
                    } else {
                        "恢复当前组件默认设置"
                    },
                    || false,
                    move || {
                        draft.update(|c| c.reset_widget_values(widget));
                        error.set(String::new());
                    },
                ))
                .child(rows(
                    palette,
                    "widget-setting",
                    fields.into_iter().map(field),
                    color_labels(),
                    move |key| {
                        values.with(|v| {
                            v.get(key)
                                .map(value)
                                .unwrap_or_else(|| Value::Text(String::new()))
                        })
                    },
                    move |key, next| {
                        draft.update(|c| {
                            let result = c.set_widget_value(widget, key.into(), widget_value(next));
                            error.set(result.err().unwrap_or_default());
                        });
                    },
                ))
                .child(when(
                    move || !error.with(String::is_empty),
                    move || {
                        text(move || error.get())
                            .text_color(move || palette().error)
                            .text_size(scaled_text(13.5))
                            .px_5()
                            .pb_3()
                    },
                ))
                .into_element()
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::{CustomWidget, WidgetId};

    #[component]
    fn Arrangement() -> impl IntoElement {
        nsh_core::element::desktop::window()
            .id("widget-settings-test")
            .content(|| {
                let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
                let id = c
                    .import_custom(
                        r#"
version = 1
[widget]
id = 'badge'
name = '徽标'
label = '{settings.caption} · {settings.mark}'
[[widget.settings]]
key = 'caption'
label = '我的文字'
type = 'text'
default = '早'
[[widget.settings]]
key = 'mark'
label = '标记样式'
type = 'icon'
options = ['star', 'clock']
default = 'star'
"#,
                    )
                    .unwrap();
                c.place_widget(Custom(id), Some(Zone::Left), 0);
                let mut other = CustomWidget::new(WidgetId::parse("basic").unwrap());
                other.name = "无参数".into();
                c.custom_widgets.push(other);
                editor(
                    signal(c),
                    signal(Custom(id)),
                    signal(BarTab::Layout),
                    crate::SettingsHistory(signal(::ui::nav::History::with_details(Page::Bar))),
                    || {},
                )
            })
            .into_element()
    }

    #[test]
    fn author_settings_preserve_focus_order_preview_and_instance_values() {
        let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Arrangement>());
        cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
        cfg.environment.os = nsh_core::platform::Os::Windows;
        cfg.viewport = Size::new(px(530.), px(1650.));
        let mut app = nsh_testing::Headless::start(cfg).unwrap();
        app.wait_for("早 · star").unwrap();
        app.press("id:bar-custom-0").unwrap();
        app.wait_for("id:widget-setting-1 >> text:星标").unwrap();
        app.wait_for("我的文字").unwrap();
        app.wait_for("标记样式").unwrap();
        app.wait_for("id:widget-gap").unwrap();
        for id in [
            "widget-foreground",
            "widget-background",
            "widget-radius",
            "widget-reset",
        ] {
            assert_eq!(app.screen().count(&format!("id:{id}")).unwrap(), 0);
        }
        app.type_text("id:widget-setting-0", "上").unwrap();
        app.press_char("好").unwrap();
        app.wait_for("id:widget-sample >> text:早上好 · star")
            .unwrap();
        app.press("id:widget-setting-1").unwrap();
        app.press("id:widget-setting-1-option-1").unwrap();
        app.wait_for("id:widget-sample >> text:早上好 · clock")
            .unwrap();
        app.wait_for("id:widget-setting-1 >> text:时钟").unwrap();
        app.press("id:widget-done").unwrap();
        app.press("id:bar-custom-1").unwrap();
        assert!(!app.shows("组件设置"));
        assert_eq!(app.screen().count("id:widget-settings-reset").unwrap(), 0);
        app.press("id:widget-done").unwrap();
        app.press("id:bar-clock").unwrap();
        app.wait_for("id:widget-background").unwrap();
        app.wait_for("id:widget-reset").unwrap();
        app.press("id:widget-setting-1").unwrap();
        app.wait_for("09:41:28").unwrap();
        app.press("id:widget-done").unwrap();
        app.press("id:bar-custom-0").unwrap();
        app.wait_for("id:widget-sample >> text:早上好 · clock")
            .unwrap();
        app.press("id:widget-settings-reset").unwrap();
        app.wait_for("早 · star").unwrap();
        app.wait_for("09:41:28").unwrap();
        assert_eq!(
            app.screen().input_field_text("id:widget-setting-0"),
            Ok(Some("早"))
        );
    }
}
