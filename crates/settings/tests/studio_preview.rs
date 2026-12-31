//! Run the test executable next to lattide-ext and lattide-tsx with a disposable LATTIDE_CONFIG.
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
#[ignore = "requires sibling lattide-ext and lattide-tsx executables and an unused LATTIDE_CONFIG path"]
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
    let wait = Duration::from_secs(12);
    app.wait_for_within("id:tsx-run", wait).unwrap();
    let before = std::fs::read(&path).unwrap();
    app.press("id:tsx-run").unwrap();
    app.press("id:tsx-show-popup").unwrap();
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
    let original = app
        .screen()
        .input_text("id:studio-source")
        .unwrap()
        .unwrap()
        .to_owned();
    let replace = |app: &mut Headless, source: &str| {
        app.type_text("id:studio-source", "").unwrap();
        app.press_key("ctrl+a").unwrap();
        app.paste("id:studio-source", &nsh_core::PasteEvent::new(source))
            .unwrap();
        assert_eq!(
            app.screen().input_text("id:studio-source").unwrap(),
            Some(source)
        );
    };
    replace(&mut app, "export default () => <Bad/>");
    app.wait_for_within("id:studio-source-problem-0", wait)
        .unwrap();
    app.wait_for_within("今日进度 · 1 / 8", wait).unwrap();
    app.press("id:studio-manifest").unwrap();
    app.press("id:studio-error-file").unwrap();
    app.wait_for_within("id:studio-source-problem-0", wait)
        .unwrap();
    assert_eq!(
        app.screen().input_text("id:studio-source").unwrap(),
        Some("export default () => <Bad/>")
    );
    replace(
        &mut app,
        "export default ({ui:{Label}}) => <Label>{'Repaired' + ' view'}</Label>",
    );
    app.wait_for_within("Repaired view", wait).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    replace(&mut app, &original);
    app.wait_for_within("今日进度 · 1 / 8", wait).unwrap();
    app.press("id:tsx-stop").unwrap();
    app.wait_for_gone("Repaired view", wait).unwrap();
    app.wait_for_gone("id:tsx-click", wait).unwrap();
    app.wait_for_within("语法检查通过", wait).unwrap();
    app.press("id:studio-readme").unwrap();
    app.press("id:markdown-source").unwrap();
    let readme = "# 计数器\n\n保留 **中文** 和空行。\n";
    replace(&mut app, readme);
    app.press("id:markdown-read").unwrap();
    app.wait_for_gone("id:studio-source", wait).unwrap();
    app.wait_for_within("id:markdown-preview", wait).unwrap();
    app.press("id:markdown-block").unwrap();
    app.press("id:markdown-source").unwrap();
    assert_eq!(
        app.screen().input_text("id:studio-source").unwrap(),
        Some(readme)
    );
    app.wait_for_within("语法检查通过", wait).unwrap();
    app.press("id:markdown-block").unwrap();
    app.type_text("id:markdown-editor", "").unwrap();
    app.press_key("ctrl+s").unwrap();
    app.wait_for_within("已保存 · 尚未启用", wait).unwrap();
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(!saved.contains("export default"));
    let config = lattide_config::Config::parse(&saved).unwrap();
    let reference = config.custom_widgets[0].extension.as_ref().unwrap();
    assert_eq!(
        std::fs::read_to_string(reference.directory(&path).unwrap().join("index.tsx")).unwrap(),
        original
    );
    let dir = reference.directory(&path).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("README.md")).unwrap(),
        readme
    );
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
    drop(app);

    // The desktop worker must never start changed code under an old grant.
    use lattide_desktop_shell::widget::{Data, tsx::Runtime};
    let data = Data::sample_for(&config.custom_widgets[0]);
    let settle = |runtime: &mut Runtime| {
        let deadline = std::time::Instant::now() + Duration::from_secs(12);
        while runtime.pending() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(20));
            assert!(runtime.poll(&data).is_empty());
        }
    };
    let mut good = Runtime::default();
    good.set_wake(std::sync::Arc::new(|| {}));
    good.load(reference, &data, false);
    settle(&mut good);
    assert!(good.frame.is_some() && good.error.is_none());
    good.event(&data, "button", "popup", 1, false);
    let deadline = std::time::Instant::now() + wait;
    while good.frame.as_ref().unwrap().sidebar[0].children[3].text != "已完成 1 次" {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
        assert!(good.poll(&data).is_empty());
    }
    // A second live instance of the same project starts with its own counter.
    let mut second = Runtime::default();
    second.load(reference, &data, false);
    settle(&mut second);
    assert_eq!(
        second.frame.unwrap().sidebar[0].children[3].text,
        "已完成 0 次"
    );
    let (project, state) = good.take_checkpoint().unwrap();
    assert_eq!(&project, reference);
    let mut resumed = Runtime::default();
    resumed.restore(state);
    resumed.load(reference, &data, false);
    settle(&mut resumed);
    assert_eq!(
        resumed.frame.unwrap().sidebar[0].children[3].text,
        "已完成 1 次"
    );
    std::fs::write(dir.join("index.tsx"), format!("{original}\n// changed")).unwrap();
    let mut changed = Runtime::default();
    changed.load(reference, &data, false);
    settle(&mut changed);
    assert!(changed.frame.is_none());
    assert!(changed.error.unwrap().error.contains("权限已改变"));

    // A failed candidate must not replace the already authorized live frame.
    let mut files = lattide_ext::project::Project::from_dir(&dir).unwrap().files;
    files.insert(
        "index.tsx".into(),
        "export default () => { throw Error('bad frame') }".into(),
    );
    let bad = lattide_ext::project::Project::from_files(files)
        .unwrap()
        .store(&path)
        .unwrap();
    good.load(&bad, &data, false);
    settle(&mut good);
    assert!(good.frame.is_some() && good.error.is_some());
    assert!(good.take_checkpoint().is_none());
    good.event(&data, "button", "popup", 1, false);
    let deadline = std::time::Instant::now() + wait;
    while good.frame.as_ref().unwrap().sidebar[0].children[3].text != "已完成 2 次" {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(20));
        assert!(good.poll(&data).is_empty());
    }
    let mut new_permissions = bad;
    new_permissions
        .permissions
        .push(lattide_config::WidgetPermission::System);
    good.load(&new_permissions, &data, false);
    assert!(good.frame.is_none());
    settle(&mut good);
    assert!(good.frame.is_none() && good.error.is_some());
    preview_player(&path, wait);
}

#[component]
fn TestPlayer() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("player")
        .content(|| lattide_settings::studio::studio(Some("now-playing")))
        .into_element()
}

fn preview_player(path: &std::path::Path, wait: Duration) {
    let src = std::fs::read_to_string(path).unwrap();
    let mut config = lattide_config::Config::parse(&src).unwrap();
    let player = lattide_ext::project::Project::from_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/extension/examples/now-playing"),
    )
    .unwrap();
    let reference = player.store(path).unwrap();
    let id = config
        .add_extension(reference, player.manifest.name, player.manifest.settings)
        .unwrap();
    assert_eq!(id.as_str(), "now-playing");
    let saved = lattide_config::save(path, &src, &config).unwrap();
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<TestPlayer>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(1240.), px(820.));
    let mut app = Headless::start(cfg).unwrap();
    app.wait_for_within("id:tsx-run", wait).unwrap();
    app.press("id:tsx-run").unwrap();
    for surface in ["id:tsx-show-popup", "id:tsx-show-sidebar"] {
        app.press(surface).unwrap();
        for control in [
            "id:widget-action-previous",
            "id:widget-action-toggle",
            "id:widget-action-next",
        ] {
            app.wait_for_within(control, wait).unwrap();
            app.press(control).unwrap();
        }
        app.wait_for_within("id:widget-cover", wait).unwrap();
        let position = "id:widget-slider-position >> role:adjustable[播放进度]";
        let volume = "id:widget-slider-volume >> role:adjustable[播放器音量]";
        app.wait_for_within(position, wait).unwrap();
        app.wait_for_within(volume, wait).unwrap();
        if surface == "id:tsx-show-popup" {
            app.wait_for_within("1:12 / 3:46", wait).unwrap();
            let thumbs = [position, volume].map(|id| app.screen().id(id).unwrap());
            app.drag(position, Point::new(px(520.), px(0.)), Default::default())
                .unwrap();
            app.wait_for_within("3:46 / 3:46", wait).unwrap();
            assert_eq!(
                thumbs,
                [position, volume].map(|id| app.screen().id(id).unwrap()),
                "updating the time must preserve panel controls"
            );
            app.drag(volume, Point::new(px(520.), px(0.)), Default::default())
                .unwrap();
        }
        app.wait_for_within("100%", wait).unwrap();
        app.wait_for_within("3:46 / 3:46", wait).unwrap();
    }
    app.press("id:tsx-stop").unwrap();
    app.press("id:studio-properties").unwrap();
    app.wait_for_within("id:studio-upgrade", wait).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), saved);
    app.wait_for_within("语法检查通过", wait).unwrap();
    let external = format!("{saved}\n# external editor\n");
    std::fs::write(path, &external).unwrap();
    app.press("id:studio-save").unwrap();
    app.wait_for_within("配置已更改，请重新加载", wait).unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), external);
}

#[component]
fn TestSettings() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("widget-parameters")
        .content(|| lattide_settings::editor(lattide_config::path()))
        .into_element()
}
