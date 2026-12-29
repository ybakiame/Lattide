use super::{page, shell, start};
use nsh_core::prelude::*;
use nsh_engine::Root;
use nsh_testing::Headless;
use nsh_ui_components::{TextScale, default_palette};
use std::time::Duration;

#[component]
fn Subscription() -> impl IntoElement {
    preview(false)
}
#[component]
fn LargeSubscription() -> impl IntoElement {
    preview(true)
}
fn preview(large: bool) -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            if large {
                global::<TextScale>().set(TextScale(1.25));
            }
            shell::page(
                move || p,
                page::Scene::List,
                shell::Page::Subscription,
                true,
            )
        })
        .into_element()
}

fn form() -> Result<Headless, String> {
    let mut app = start(Root::of::<Subscription>(), 940.);
    app.wait_for("id:sub.save")?;
    Ok(app)
}

#[test]
fn switching_automatic_updates_preserves_explicit_and_inherited_values() -> Result<(), String> {
    let mut app = form()?;
    assert!(!app.screen().enabled("id:sub.save")?);
    app.press("id:sub.interval")?;
    app.press("id:sub.interval-6h")?;
    app.wait_for("1 项未保存")?;
    app.press("id:sub.auto")?;
    assert!(!app.screen().matches("id:sub.interval")?);
    app.wait_for("2 项未保存")?;
    app.press("id:sub.auto")?;
    app.wait_for("id:sub.interval >> text:每 6 小时")?;
    app.press("id:sub.interval")?;
    app.press("id:sub.interval-global")?;
    assert!(!app.screen().enabled("id:sub.save")?);
    app.press("id:sub.advanced")?;
    app.type_text("id:sub.timeout", "15")?;
    assert!(app.screen().enabled("id:sub.save")?);
    app.press("id:sub.inherit")?;
    assert!(!app.screen().enabled("id:sub.save")?);
    assert_eq!(app.screen().input_text("id:sub.timeout")?, Some(""));
    Ok(())
}

#[test]
fn collapsed_invalid_field_can_be_reopened_and_corrected_from_footer() -> Result<(), String> {
    let mut app = form()?;
    app.press("id:sub.advanced")?;
    app.type_text("id:sub.timeout", "180")?;
    assert!(app.screen().accessibility_state("id:sub.timeout")?.invalid);
    assert!(
        app.screen()
            .accessibility_description("id:sub.timeout")?
            .unwrap()
            .contains("120")
    );
    app.press("id:sub.advanced")?;
    assert!(!app.screen().matches("id:sub.timeout")?);
    assert!(!app.screen().enabled("id:sub.save")?);
    app.wait_for("id:sub.advanced >> text:有错误，请展开修正")?;
    app.press("id:sub.locate")?;
    app.wait_for("id:sub.timeout")?;
    assert_eq!(app.screen().input_text("id:sub.timeout")?, Some("180"));
    app.press_key("end")?;
    app.press_key("backspace")?;
    assert_eq!(app.screen().input_text("id:sub.timeout")?, Some("18"));
    assert!(app.screen().enabled("id:sub.save")?);
    assert!(!app.screen().accessibility_state("id:sub.timeout")?.invalid);
    app.clear("id:sub.address")?;
    app.type_text("id:sub.address", "https://user:pass@example.org")?;
    assert!(app.screen().accessibility_state("id:sub.address")?.invalid);
    assert!(!app.screen().enabled("id:sub.save")?);
    app.clear("id:sub.name")?;
    app.wait_for("2 项需要修正")?;
    Ok(())
}

#[test]
fn cancel_requires_confirmation_and_restores_fields_outside_the_view() -> Result<(), String> {
    let mut app = form()?;
    app.press("id:sub.advanced")?;
    app.type_text("id:sub.agent", "Desktop")?;
    app.press("id:sub.advanced")?;
    app.press("id:sub.auto")?;
    app.press("id:nav.rules")?;
    app.wait_for("id:nav.subscription >> text:未保存")?;
    app.press_key("ctrl+s")?;
    app.press("id:nav.back")?;
    assert!(app.screen().enabled("id:sub.save")?);
    app.press("id:sub.cancel")?;
    app.wait_for("id:sub.discard")?;
    app.press_key("ctrl+s")?;
    app.press_key("enter")?;
    app.wait_for_gone("id:sub.discard", Duration::from_secs(1))?;
    app.wait_for("2 项未保存")?;
    app.press("id:sub.cancel")?;
    app.press("id:confirm")?;
    app.wait_for("id:sub.interval")?;
    app.press("id:sub.advanced")?;
    assert_eq!(app.screen().input_text("id:sub.agent")?, Some(""));
    assert!(!app.screen().enabled("id:sub.cancel")?);
    Ok(())
}

#[test]
fn failed_save_preserves_settings_until_acknowledged() -> Result<(), String> {
    let mut app = form()?;
    app.press("id:sub.advanced")?;
    app.type_text("id:sub.timeout", "30")?;
    app.press_key("ctrl+s")?;
    app.wait_for("id:sub.save >> text:保存中…")?;
    for id in [
        "sub.name",
        "sub.address",
        "sub.auto",
        "sub.interval",
        "sub.timeout",
        "sub.agent",
        "sub.inherit",
        "sub.save",
        "sub.cancel",
    ] {
        assert!(!app.screen().enabled(&format!("id:{id}"))?, "{id}");
    }
    app.wait_for("id:sub.save >> text:重试保存")?;
    assert_eq!(app.screen().input_text("id:sub.timeout")?, Some("30"));
    app.press("id:sub.save")?;
    app.wait_for("已保存，下次更新时生效")?;
    assert!(!app.screen().enabled("id:sub.save")?);
    app.press("id:sub.inherit")?;
    app.press("id:sub.cancel")?;
    app.press("id:confirm")?;
    app.wait_for_gone("id:sub.discard", Duration::from_secs(1))?;
    assert_eq!(app.screen().input_text("id:sub.timeout")?, Some("30"));
    Ok(())
}

#[test]
fn aligned_editors_stack_without_losing_text_or_pushing_actions_offscreen() -> Result<(), String> {
    let mut app = form()?;
    app.press("id:sub.advanced")?;
    let left = |app: &Headless, id: &str| -> Result<_, String> {
        Ok(app.screen().layout(id)?.unwrap().bounds.origin.x)
    };
    for id in [
        "id:sub.address",
        "id:sub.interval",
        "id:sub.timeout",
        "id:sub.agent",
    ] {
        assert_eq!(left(&app, id)?, left(&app, "id:sub.name")?, "{id}");
    }
    app.type_text("id:sub.agent", "Desktop")?;
    app.set_viewport(Size::new(px(390.), px(360.)))?;
    assert_eq!(app.screen().input_text("id:sub.agent")?, Some("Desktop"));
    assert_eq!(left(&app, "id:sub.name")?, left(&app, "id:sub.interval")?);
    let mut app = start(Root::of::<LargeSubscription>(), 390.);
    app.wait_for("id:sub.advanced")?;
    app.press("id:sub.advanced")?;
    for id in ["id:sub.advanced", "id:sub.timeout", "id:sub.agent"] {
        assert!(!app.screen().layout(id)?.unwrap().clipped, "{id}");
    }
    app.type_text("id:sub.timeout", "999")?;
    for id in [
        "sub.timeout",
        "sub.inherit",
        "sub.locate",
        "sub.save",
        "sub.cancel",
    ] {
        let layout = app.screen().layout(&format!("id:{id}"))?.unwrap();
        assert!(!layout.clipped, "{id}: {layout:?}");
    }
    Ok(())
}

#[test]
fn short_window_reveals_the_first_invalid_field_without_moving_the_footer() -> Result<(), String> {
    let mut app = start(Root::of::<LargeSubscription>(), 390.);
    app.wait_for("id:sub.advanced")?;
    app.press("id:sub.advanced")?;
    app.type_text("id:sub.timeout", "130")?;
    app.press("id:sub.advanced")?;
    app.set_viewport(Size::new(px(390.), px(340.)))?;
    let location = app.screen().layout("id:sub.save")?.unwrap().bounds;
    app.press("id:sub.locate")?;
    let field = app.screen().layout("id:sub.timeout")?.unwrap();
    assert!(!field.clipped, "{field:?}");
    assert_eq!(
        app.screen().layout("id:sub.save")?.unwrap().bounds,
        location
    );
    app.press_key("ctrl+s")?;
    assert!(app.screen().enabled("id:sub.cancel")?);
    Ok(())
}
