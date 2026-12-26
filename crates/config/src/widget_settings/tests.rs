use super::*;
use crate::{DEFAULT, WidgetId, WidgetValue::*};

const PACKAGE: &str = r#"
version = 2
[widget]
id = 'mood'
name = '心情'
label = 'Mood'
[widget.tsx]
version = '1.0.0'
api = 1
bar = 'export default function Widget() { return <Label>Mood</Label> }'
[[widget.settings]]
key = 'accent'
label = '强调色'
type = 'color'
default = '#ab12CD'
[[widget.settings]]
key = 'offset'
label = '偏移'
type = 'number'
min = -3
max = 4
default = 0
[[widget.settings]]
key = 'showTitle'
label = '显示标题'
type = 'boolean'
default = true
[[widget.settings]]
key = 'my_note'
label = '备注'
type = 'text'
default = ''
[[widget.settings]]
key = 'mode'
label = '模式'
type = 'enum'
options = ['简洁', '完整']
default = '简洁'
[[widget.settings]]
key = 'icon'
label = '图标'
type = 'icon'
options = ['clock', 'star']
default = 'clock'
"#;

#[test]
fn custom_values_are_local_typed_and_independent_of_consent() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = c.import_custom(PACKAGE).unwrap();
    let widget = Widget::Custom(id);
    let defaults = c.setting_values(widget);
    assert_eq!(defaults.len(), 6);
    assert_eq!(defaults["offset"], Number(0));
    assert_eq!(defaults["showTitle"], Bool(true));
    assert_eq!(c.widget_settings(widget)[0].kind, SettingType::Color);
    c.custom_mut(id).unwrap().script_enabled = true;
    for (key, value) in [
        ("accent", Text("#001122".into())),
        ("offset", Number(-3)),
        ("showTitle", Bool(false)),
        ("my_note", Text("我的备注".into())),
        ("mode", Text("完整".into())),
        ("icon", Text("star".into())),
    ] {
        c.set_widget_value(widget, key.into(), value.clone())
            .unwrap();
        assert_eq!(c.setting_values(widget)[key], value);
    }
    let saved = c.edit(DEFAULT).unwrap();
    assert!(saved.contains("[custom_widgets.values]"));
    assert_eq!(Config::parse(&saved).unwrap(), c);
    let copy = c.duplicate_custom(id).unwrap();
    assert!(!c.custom(copy).unwrap().script_enabled);
    assert_eq!(
        c.setting_values(Widget::Custom(copy)),
        c.setting_values(widget)
    );
    c.reset_widget_values(Widget::Custom(copy));
    assert_eq!(c.setting_values(Widget::Custom(copy)), defaults);
    assert_eq!(c.setting_values(widget)["offset"], Number(-3));
    let shared = c.export_custom(id).unwrap();
    assert!(shared.contains("[[widget.settings]]"));
    assert!(!shared.contains("我的备注") && !shared.contains("[widget.values]"));
    assert!(!shared.contains("script_enabled"));
    assert!(c.custom(id).unwrap().script_enabled);
    let forged = format!("{shared}\n[widget.values]\nmy_note = 'injected'");
    let imported = c.import_custom(&forged).unwrap();
    assert!(c.custom(imported).unwrap().values.is_empty());
    assert_eq!(c.setting_values(Widget::Custom(imported)), defaults);
    assert_eq!(Config::parse(&c.edit(&saved).unwrap()).unwrap(), c);
}

#[test]
fn invalid_declarations_do_not_insert_a_partial_instance() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let before = c.clone();
    for invalid in [
        "1st",
        "invalid-key",
        "x.y",
        "_a",
        "__proto__",
        "constructor",
        "prototype",
        "offset",
        "非英文",
        "",
        "abcdefghijklmnopqrstuvwxyz0123456",
    ] {
        let src = PACKAGE.replace("key = 'accent'", &format!("key = '{invalid}'"));
        assert!(c.import_custom(&src).is_err(), "{invalid}");
    }
    for (old, new) in [
        ("强调色", " "),
        ("#ab12CD", "red"),
        ("min = -3", "min = 4"),
        ("min = -3", "min = -1000001"),
        ("max = 4", "max = 1000001"),
        ("max = 4", ""),
        ("default = 0", "default = 5"),
        ("default = true", "default = 1"),
        ("type = 'boolean'", "type = 'invalid'"),
        ("type = 'text'", "type = 'text'\nmin = 0"),
        ("type = 'text'", "type = 'text'\noptions = ['a']"),
        ("type = 'text'", "type = 'text'\nscript_enabled = true"),
        ("options = ['简洁', '完整']", ""),
        ("options = ['clock', 'star']", "options = []"),
        ("'clock', 'star'", "'clock', 'moon-unknown'"),
        ("'简洁', '完整'", "'简洁', '简洁'"),
        ("'简洁', '完整'", "'简洁', ''"),
        ("default = '简洁'", "default = '缺失'"),
    ] {
        let src = PACKAGE.replace(old, new);
        assert_ne!(src, PACKAGE);
        assert!(c.import_custom(&src).is_err(), "{src}");
    }
    assert_eq!(c, before);
}

#[test]
fn share_size_and_option_count_have_inclusive_upper_bounds() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let mut package = PACKAGE.to_owned();
    package.push_str(&" ".repeat(crate::MAX_SHARE_BYTES - package.len()));
    let id = c.import_custom(&package).unwrap();
    package.push(' ');
    assert!(c.import_custom(&package).is_err());
    assert_eq!(c.custom_widgets.len(), 1);

    let options = &mut c.custom_mut(id).unwrap().settings[4].options;
    options.extend((2..32).map(|n| format!("选项 {n}")));
    let shared = c.export_custom(id).unwrap();
    let copy = c.import_custom(&shared).unwrap();
    let declaration = &mut c.custom_mut(copy).unwrap().settings[4];
    assert_eq!(declaration.options.len(), 32);
    declaration.options.push("额外".into());
    assert!(c.export_custom(copy).is_err());
}

#[test]
fn invalid_overrides_are_rejected_on_edit_and_load() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = c.import_custom(PACKAGE).unwrap();
    let before = c.clone();
    for (key, value) in [
        ("missing", Bool(true)),
        ("accent", Text("#12345g".into())),
        ("offset", Number(5)),
        ("offset", Text("2".into())),
        ("showTitle", Text("true".into())),
        ("my_note", Text("a\nb".into())),
        ("my_note", Text("字".repeat(257))),
        ("mode", Text("other".into())),
        ("icon", Text("check".into())),
    ] {
        assert!(
            c.set_widget_value(Widget::Custom(id), key.into(), value)
                .is_err()
        );
        assert_eq!(c, before);
    }
    let missing = Widget::Custom(WidgetId::parse("missing").unwrap());
    assert!(
        c.set_widget_value(missing, "offset".into(), Number(2))
            .is_err()
    );
    assert_eq!(c, before);
    let saved = c.edit(DEFAULT).unwrap();
    for value in ["offset = 0.5", "offset = 10", "bad = 1", "accent = false"] {
        assert!(Config::parse(&format!("{saved}\n[custom_widgets.values]\n{value}")).is_err());
    }
}

#[test]
fn bound_count_and_both_default_and_resolved_payloads() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = c.import_custom(PACKAGE).unwrap();
    let w = c.custom_mut(id).unwrap();
    let text = w.settings[3].clone();
    w.settings = (0..24)
        .map(|i| WidgetSetting {
            key: format!("key{i}"),
            ..text.clone()
        })
        .collect();
    assert!(w.validate().is_ok());
    w.settings.push(text);
    assert!(w.validate().is_err());
    w.settings.pop();
    let large = Text("😀".repeat(256));
    for i in 0..7 {
        c.set_widget_value(Widget::Custom(id), format!("key{i}"), large.clone())
            .unwrap();
    }
    let before = c.clone();
    assert!(
        c.set_widget_value(Widget::Custom(id), "key7".into(), large.clone())
            .is_err()
    );
    assert_eq!(c, before);
    let w = c.custom_mut(id).unwrap();
    for setting in &mut w.settings {
        setting.default = large.clone();
        w.values.insert(setting.key.clone(), Text(String::new()));
    }
    assert!(w.validate().is_err());
}

#[test]
fn builtin_settings_validate_and_preserve_untouched_fields() {
    let pristine = Config::parse(DEFAULT).unwrap();
    for widget in Widget::ALL {
        let settings = pristine.widget_settings(widget);
        validate(&settings, &WidgetValues::new()).unwrap();
        assert_eq!(pristine.setting_values(widget).len(), settings.len());
    }
    for initial in [
        "[builtin_settings.clock]\nformat = '12h' # preserve",
        "builtin_settings = {clock = {format = '12h'}} # preserve",
        "builtin_settings.clock.format = '12h' # preserve",
    ] {
        let src = format!("gap=8\ncolumn_width=50\nbar=true\n{initial}\n");
        let mut c = Config::parse(&src).unwrap();
        assert_eq!(
            c.setting_values(Widget::Clock)["format"],
            Text("12h".into())
        );
        assert_eq!(c.edit(&src).unwrap(), src);
        c.set_widget_value(Widget::Clock, "showSeconds".into(), Bool(true))
            .unwrap();
        c.set_widget_value(Widget::Volume, "step".into(), Number(20))
            .unwrap();
        let saved = c.edit(&src).unwrap();
        assert!(saved.contains("# preserve"));
        assert_eq!(Config::parse(&saved).unwrap(), c);
        c.reset_widget_values(Widget::Volume);
        let changed = c.edit(&saved).unwrap();
        assert_eq!(Config::parse(&changed).unwrap(), c);
        c.reset_widget_values(Widget::Clock);
        let reset = c.edit(&changed).unwrap();
        assert!(!reset.contains("builtin_settings"));
        assert_eq!(Config::parse(&reset).unwrap(), c);
        assert_eq!(
            c.setting_values(Widget::Clock),
            pristine.setting_values(Widget::Clock)
        );
    }
    let mut c = pristine.clone();
    for (widget, key, value) in [
        (Widget::Clock, "format", Text("invalid".into())),
        (Widget::Clock, "showSeconds", Number(1)),
        (Widget::Volume, "step", Number(21)),
        (Widget::Cpu, "missing", Bool(true)),
    ] {
        assert!(c.set_widget_value(widget, key.into(), value).is_err());
        assert_eq!(c, pristine);
    }
    for invalid in [
        "[builtin_settings.'custom.mood']",
        "[builtin_settings.clock]\nunknown=true",
        "[builtin_settings.volume]\nstep=0",
    ] {
        assert!(Config::parse(&format!("{DEFAULT}\n{invalid}")).is_err());
    }
}
