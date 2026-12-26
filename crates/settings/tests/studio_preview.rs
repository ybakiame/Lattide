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
    let replace = |app: &mut Headless, source| {
        app.type_text("id:studio-source", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.type_text("id:studio-source", source).unwrap();
    };
    replace(&mut app, "export default () => <Bad/>");
    app.wait_for_within("id:studio-source-problem-0", wait)
        .unwrap();
    app.wait_for_within("今日进度 · 0 / 8", wait).unwrap();
    replace(
        &mut app,
        "export default () => <Label>{'Repaired' + ' view'}</Label>",
    );
    app.wait_for_within("Repaired view", wait).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    app.press("id:tsx-stop").unwrap();
    app.wait_for_gone("Repaired view", wait).unwrap();
}
