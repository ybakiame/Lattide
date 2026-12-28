//! Run the test executable next to lattide-tsx with a disposable LATTIDE_CONFIG.
use nsh_core::prelude::*;
use nsh_testing::Headless;
use std::time::Duration;

#[component]
fn TestStudio() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("studio")
        .content(|| lattide_settings::studio::studio(None))
        .into_element()
}

#[test]
#[ignore = "requires a sibling lattide-tsx executable and an unused LATTIDE_CONFIG path"]
fn edit_break_and_repair_live_preview() {
    let path = std::path::PathBuf::from(std::env::var_os("LATTIDE_CONFIG").unwrap());
    assert!(!path.exists());
    assert!(
        std::env::current_exe()
            .unwrap()
            .with_file_name(format!("lattide-tsx{}", std::env::consts::EXE_SUFFIX))
            .is_file()
    );
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<TestStudio>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(1240.), px(820.));
    let mut app = Headless::start(cfg).unwrap();
    let wait = Duration::from_secs(5);
    app.wait_for_within("id:tsx-run", wait).unwrap();
    let before = std::fs::read(&path).unwrap();
    app.press("id:tsx-run").unwrap();
    app.press("id:studio-popup").unwrap();
    app.wait_for_within("今日进度 · 0 / 8", wait).unwrap();
    let mut previous: Option<(f32, f32, f32)> = None;
    for id in [
        "tsx-click",
        "tsx-right",
        "tsx-middle",
        "tsx-scroll-up",
        "tsx-scroll-down",
    ] {
        let rect = app
            .screen()
            .layout(&format!("id:{id}"))
            .unwrap()
            .unwrap()
            .bounds;
        if let Some((y, width, right)) = previous {
            assert_eq!(rect.origin.y.0, y);
            assert!((rect.size.width.0 - width).abs() <= 1.);
            assert!(rect.origin.x.0 >= right);
        }
        previous = Some((
            rect.origin.y.0,
            rect.size.width.0,
            rect.origin.x.0 + rect.size.width.0,
        ));
    }
    app.press("id:widget-action >> nth=0").unwrap();
    app.wait_for_within("今日进度 · 1 / 8", wait).unwrap();
    app.press("id:studio-reference").unwrap();
    app.wait_for_gone("id:tsx-click", wait).unwrap();
    app.press("id:studio-preview").unwrap();
    app.wait_for_within("今日进度 · 1 / 8", wait).unwrap();
    let replace = |app: &mut Headless, source| {
        app.type_text("id:studio-source", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:studio-source", source).unwrap();
    };
    replace(&mut app, "export default () => <Bad/>");
    app.wait_for_within("id:studio-source-problem-0", wait)
        .unwrap();
    app.wait_for_within("今日进度 · 1 / 8", wait).unwrap();
    replace(
        &mut app,
        "export default () => <Label>{'Repaired' + ' view'}</Label>",
    );
    app.wait_for_within("Repaired view", wait).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    app.press("id:tsx-stop").unwrap();
    app.wait_for_gone("Repaired view", wait).unwrap();
    app.wait_for_gone("id:tsx-click", wait).unwrap();
    app.wait_for_within("语法检查通过", wait).unwrap();
    app.press_key("ctrl+s").unwrap();
    app.wait_for_within("已保存 · 尚未启用", wait).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("Repaired"));
    drop(app);

    // The saved instance now belongs to the settings draft. Switching a
    // parameter must update the preview without losing its live counter.
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<TestSettings>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(840.), px(860.));
    let mut app = Headless::start(cfg).unwrap();
    let saved = std::fs::read(&path).unwrap();
    app.wait_for("id:nav-bar").unwrap();
    for id in ["nav-bar", "bar-custom-0", "tsx-run", "tsx-show-sidebar"] {
        app.press(&format!("id:{id}")).unwrap();
    }
    app.wait_for_within("2026-12-26 · 09:41", wait).unwrap();
    app.press("id:widget-action >> nth=0").unwrap();
    app.wait_for_within("已完成 1 次", wait).unwrap();
    app.press("id:widget-setting-3").unwrap();
    app.wait_for_within("2026-12-26", wait).unwrap();
    app.wait_for_gone("2026-12-26 · 09:41", wait).unwrap();
    app.press("id:widget-settings-reset").unwrap();
    app.wait_for_within("2026-12-26 · 09:41", wait).unwrap();
    app.wait_for_within("已完成 1 次", wait).unwrap();
    app.press("id:widget-done").unwrap();
    app.wait_for_gone("id:tsx-stop", wait).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}

#[component]
fn TestSettings() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("widget-parameters")
        .content(|| lattide_settings::editor(lattide_config::path()))
        .into_element()
}
