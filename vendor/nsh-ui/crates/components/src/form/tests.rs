use super::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use std::collections::BTreeMap;

fn palette() -> crate::SurfacePalette {
    use nsh_ui_palette::operator::ThemeId;
    crate::operator_palette(&ThemeId::Teal.colors(&Default::default(), false, false))
}

#[component]
fn FormTest() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("form-test")
        .content(|| {
            let controls = [
                Field::new("level", "Level", Control::Number(-2, 3)),
                Field::new("enabled", "Enabled", Control::Boolean),
                Field::new("name", "Name", Control::Text),
                Field::new(
                    "mode",
                    "Mode",
                    Control::Select(vec![
                        SelectItem::new("a", "First"),
                        SelectItem::new("b", "Second"),
                    ]),
                ),
                Field::new(
                    "symbol",
                    "Icon",
                    Control::Icons(
                        vec![
                            SelectItem::new("one", "Sun"),
                            SelectItem::new("two", "Moon"),
                        ],
                        |value| text(format!("glyph-{value}")).into_element(),
                    ),
                ),
                Field::new("accent", "Accent", Control::Color),
            ];
            let defaults = || {
                BTreeMap::from([
                    ("level".to_owned(), Value::Number(0)),
                    ("enabled".into(), Value::Bool(false)),
                    ("name".into(), Value::Text("A".into())),
                    ("mode".into(), Value::Text("a".into())),
                    ("symbol".into(), Value::Text("one".into())),
                    ("accent".into(), Value::Text("#123456".into())),
                ])
            };
            let data = signal(defaults());
            let colors = ColorLabels {
                channel: |_| "Channel".into(),
                presets: &[(0x386ABA, "Blue")],
                confirm: "OK",
                cancel: "Cancel",
            };
            view()
                .child(rows(
                    palette,
                    "form",
                    controls,
                    colors,
                    move |key| data.with(|d| d[key].clone()),
                    move |key, value| {
                        data.update(|d| {
                            d.insert(key.to_owned(), value);
                        })
                    },
                ))
                .child(
                    crate::button::button(palette, "Reset")
                        .test_id("reset")
                        .on_press(move || data.set(defaults())),
                )
                .child(text(move || {
                    data.with(|d| {
                        format!(
                            "{:?} {:?} {:?} {:?} {:?} {:?}",
                            d["level"],
                            d["enabled"],
                            d["name"],
                            d["mode"],
                            d["symbol"],
                            d["accent"]
                        )
                    })
                }))
        })
        .into_element()
}

fn start() -> Headless {
    let mut cfg = EngineConfig::new(Root::of::<FormTest>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(600.), px(920.));
    let mut app = Headless::start(cfg).unwrap();
    app.wait_for("id:form-5").unwrap();
    app
}

#[test]
fn controls_report_typed_values_and_follow_external_resets() {
    let mut app = start();
    app.wait_for("id:form-4 >> text:glyph-one").unwrap();
    app.press_key("tab").unwrap();
    app.press_key("end").unwrap();
    app.wait_for("3").unwrap();
    app.press_key("home").unwrap();
    app.wait_for("-2").unwrap();
    app.press("id:form-1").unwrap();
    app.type_text("id:form-2", "中文").unwrap();
    app.press("id:form-3").unwrap();
    app.press("id:form-3-option-1").unwrap();
    app.press("id:form-4").unwrap();
    app.wait_for("id:form-4-option-1 >> text:glyph-two")
        .unwrap();
    app.press("id:form-4-option-1").unwrap();
    app.wait_for("id:form-4 >> text:glyph-two").unwrap();
    app.wait_for(r##"Number(-2) Bool(true) Text("A中文") Text("b") Text("two") Text("#123456")"##)
        .unwrap();
    app.press("id:reset").unwrap();
    app.wait_for("id:form-4 >> text:glyph-one").unwrap();
    app.wait_for("id:form-3 >> text:First").unwrap();
    assert_eq!(app.screen().input_field_text("id:form-2"), Ok(Some("A")));
    app.wait_for("0").unwrap();
}

#[test]
fn color_changes_only_on_confirmation() {
    let mut app = start();
    for action in ["cancel", "confirm"] {
        app.press("id:form-5").unwrap();
        app.wait_for("id:color-picker-swatch-0").unwrap();
        app.type_text("id:color-picker-hex", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:color-picker-hex", " aB07").unwrap();
        app.press_key("enter").unwrap();
        app.wait_for("id:color-picker-error").unwrap();
        app.type_text("id:color-picker-hex", "e8 ").unwrap();
        app.wait_for("#AB07E8").unwrap();
        app.press("id:color-picker-swatch-0").unwrap();
        assert_eq!(
            app.screen().input_field_text("id:color-picker-hex"),
            Ok(Some("#386ABA"))
        );
        app.wait_for("id:form-5 >> text:#123456").unwrap();
        app.press(&format!("id:color-picker-{action}")).unwrap();
    }
    app.wait_for("id:form-5 >> text:#386ABA").unwrap();
}

#[test]
fn long_editors_share_a_track_and_stack_while_retaining_input() -> Result<(), String> {
    let mut app = start();
    let width = |app: &Headless, id: &str| -> Result<_, String> {
        let layout = app.screen().layout(id)?.unwrap();
        assert!(!layout.clipped, "{id}");
        Ok(layout.bounds.size.width.0)
    };
    app.set_viewport(Size::new(px(760.), px(920.)))?;
    app.type_text("id:form-2", "B")?;
    for id in ["id:form-2", "id:form-3", "id:form-4"] {
        assert_eq!(width(&app, id)?, crate::scale::FIELD, "{id}");
    }
    app.set_viewport(Size::new(px(390.), px(920.)))?;
    let full = width(&app, "id:form-2")?;
    assert!(full > crate::scale::FIELD);
    assert_eq!(width(&app, "id:form-3")?, full);
    assert_eq!(width(&app, "id:form-4")?, full);
    assert_eq!(app.screen().input_text("id:form-2")?, Some("AB"));
    Ok(())
}
