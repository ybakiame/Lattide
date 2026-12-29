#[path = "reports/page.rs"]
mod page;

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{SurfacePalette, TextScale, default_palette};
use std::time::Duration;

fn window(body: impl Fn(fn() -> SurfacePalette) -> AnyElement + 'static) -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || body(default_palette))
}

#[component]
fn Delivery() -> impl IntoElement {
    window(|p| page::delivery(p, false))
}

#[component]
fn Diagnostics() -> impl IntoElement {
    window(|p| page::diagnostics(p, false))
}

#[component]
fn Permissions() -> impl IntoElement {
    window(|p| {
        global::<TextScale>().set(TextScale(1.25));
        page::permissions(p, true, false)
    })
}

fn start(root: Root, width: f32) -> Result<Headless, String> {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(width), px(700.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    Ok(app)
}

#[test]
fn keyboard_disclosures_are_independent_and_keep_focus() -> Result<(), String> {
    let mut app = start(Root::of::<Delivery>(), 760.)?;
    let first = "id:report.failed";
    app.wait_for(first)?;
    assert_eq!(
        app.screen().id(first)?,
        app.screen()
            .id("role:button[订阅更新 · 失败 · 更新超时，未找到关联复检。]")?
    );
    assert_eq!(
        app.screen().accessibility_state(first)?.expanded,
        Some(true)
    );
    app.press_key("tab")?;
    app.press_key("enter")?;
    assert_eq!(
        app.screen().accessibility_state(first)?.expanded,
        Some(false)
    );
    assert!(!app.screen().matches("text:Linux · 订阅刷新与超时处理")?);
    app.press_key("space")?;
    app.wait_for("Linux · 订阅刷新与超时处理")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("更新本地缓存 · 703bd29f")?;
    assert_eq!(
        app.screen().accessibility_state(first)?.expanded,
        Some(true)
    );
    Ok(())
}

#[test]
fn reflow_keeps_row_identity_and_evidence() -> Result<(), String> {
    let mut app = start(Root::of::<Delivery>(), 760.)?;
    let row = "id:report.failed";
    app.wait_for(row)?;
    let original = app.screen().id(row)?;
    let x = |app: &Headless, s| -> Result<_, String> {
        Ok(app.screen().layout(s)?.unwrap().bounds.origin.x)
    };
    assert_eq!(x(&app, "text:订阅更新")?, x(&app, "text:规则集缓存")?);
    let value = "text:Linux · 订阅刷新与超时处理";
    assert!(x(&app, value)? > x(&app, "text:范围")?);
    app.set_viewport(Size::new(px(390.), px(660.)))?;
    assert_eq!(app.screen().id(row)?, original);
    assert_eq!(x(&app, value)?, x(&app, "text:范围")?);
    assert!(!app.screen().layout(value)?.unwrap().clipped);
    Ok(())
}

#[test]
fn diagnostic_refresh_keeps_evidence_and_updates_spoken_result() -> Result<(), String> {
    let mut app = start(Root::of::<Diagnostics>(), 760.)?;
    let run = "id:diagnostics.run";
    let step = "id:step.tcp";
    app.wait_for(run)?;
    let original = app.screen().id(step)?;
    assert_eq!(app.screen().count("role:button")?, 3);
    app.press(run)?;
    assert!(app.screen().accessibility_state(run)?.busy);
    assert!(!app.screen().enabled(run)?);
    app.wait_for("等待 5 秒后仍未收到响应")?;
    app.press("id:step.dns")?;
    app.wait_for_within("已建立 TCP 连接", Duration::from_secs(4))?;
    assert!(app.screen().enabled(run)?);
    assert_eq!(app.screen().id(step)?, original);
    assert_eq!(
        app.screen()
            .id("role:button[直连 TCP 443 · 通过 · 直连可达。 · 86 ms]")?,
        original
    );
    assert_eq!(
        app.screen().accessibility_state("id:step.dns")?.expanded,
        Some(true)
    );
    Ok(())
}

#[test]
fn pause_and_revoke_are_distinct_and_reversible_by_keyboard() -> Result<(), String> {
    let mut app = start(Root::of::<Permissions>(), 390.)?;
    let cmd = "id:source.main";
    app.wait_for(cmd)?;
    let original = app.screen().id(cmd)?;
    assert!(!app.screen().layout(cmd)?.unwrap().clipped);
    assert_eq!(
        original,
        app.screen().id("role:button[撤销授权 local.release]")?
    );
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("待撤销")?;
    assert_eq!(
        original,
        app.screen().id("role:button[恢复授权 local.release]")?
    );
    assert_eq!(app.screen().count("text:已暂停")?, 2);
    app.press_key("space")?;
    assert_eq!(app.screen().count("text:已暂停")?, 3);
    app.press("id:source.test")?;
    app.press("id:sources.enabled")?;
    assert_eq!(app.screen().count("text:已授权")?, 2);
    assert_eq!(
        app.screen().id("id:source.test")?,
        app.screen().id("role:button[恢复授权 local.tests]")?
    );
    Ok(())
}

#[test]
fn keyboard_retry_remains_available_unless_focus_moves_to_evidence() -> Result<(), String> {
    let mut app = start(Root::of::<Diagnostics>(), 760.)?;
    let run = "id:diagnostics.run";
    app.wait_for(run)?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for_within("已建立 TCP 连接", Duration::from_secs(4))?;
    app.press_key("space")?;
    assert!(
        app.screen().accessibility_state(run)?.busy,
        "lost retry focus"
    );
    app.press_key("tab")?;
    app.wait_for_within("直连已恢复，仍有 1 项跳过。", Duration::from_secs(4))?;
    app.press_key("enter")?;
    assert_eq!(
        app.screen().accessibility_state("id:step.dns")?.expanded,
        Some(true)
    );
    Ok(())
}
