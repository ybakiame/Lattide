use super::*;
use nsh_testing::Headless;
use std::{path::PathBuf, sync::OnceLock, time::Duration};
static PATH: OnceLock<PathBuf> = OnceLock::new();
const WAIT: Duration = Duration::from_secs(2);

#[component]
fn Harness() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("widget-settings")
        .content(|| crate::editor(PATH.get().unwrap().clone()))
        .into_element()
}

fn press(app: &mut Headless, ids: &[&str]) {
    for id in ids {
        let selector = format!("id:{id}");
        app.wait_for_within(&selector, WAIT).unwrap();
        app.press(&selector).unwrap();
    }
}

#[test]
fn visual_editor_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("settings.toml");
    PATH.set(path.clone()).unwrap();
    let disk = || Config::parse(&lattide_config::open(&path).unwrap()).unwrap();
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Harness>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(840.), px(1300.));
    let mut app = Headless::start(cfg).unwrap();
    press(
        &mut app,
        &[
            "nav-bar",
            "bar-library",
            "library-templates",
            "custom-counter",
            "custom-script-tab",
            "custom-script-help",
            "custom-script-enabled",
            "settings-save",
        ],
    );
    app.wait_for_within("已保存", WAIT).unwrap();
    assert!(disk().custom_widgets[0].script_enabled);
    app.wait_for_within("示例  return { text: data.clock, visible: true };", WAIT)
        .unwrap();
    app.press("id:custom-script-help").unwrap();
    app.wait_for_gone("示例  return { text: data.clock, visible: true };", WAIT)
        .unwrap();
    app.type_text("id:custom-script", " ").unwrap();
    press(&mut app, &["settings-save"]);
    assert!(!disk().custom_widgets[0].script_enabled);
    press(&mut app, &["custom-script-enabled", "settings-save"]);
    let share = tmp.path().join("sample.toml");
    app.on_save_dialog(Some(share.clone())).unwrap();
    press(&mut app, &["custom-manage", "custom-export"]);
    app.wait_for_within("组件已导出，副本中的脚本已停用。", WAIT)
        .unwrap();
    assert!(share.exists());
    press(
        &mut app,
        &[
            "custom-duplicate",
            "custom-actions",
            "custom-click",
            "custom-click-sidebar",
            "custom-data",
        ],
    );
    app.type_text("id:custom-source", "local.ci").unwrap();
    press(
        &mut app,
        &["custom-source-apply", "custom-grant", "settings-save"],
    );
    let c = disk();
    assert_eq!(c.custom_widgets.len(), 2);
    let copy = &c.custom_widgets[1];
    assert!(!copy.script_enabled);
    assert_eq!(copy.on_click, WidgetAction::Sidebar);
    assert!(c.source_enabled(copy.source.unwrap()));
    press(&mut app, &["custom-permissions", "custom-external"]);
    app.wait_for_within("已暂停", WAIT).unwrap();
    press(&mut app, &["custom-revoke-0", "custom-external"]);
    app.wait_for_within("待撤销", WAIT).unwrap();
    assert!(disk().source_enabled(copy.source.unwrap()));
    press(&mut app, &["custom-revoke-0"]);
    app.wait_for_within("已授权", WAIT).unwrap();
    assert!(!app.shows("有未保存的修改"));
    press(
        &mut app,
        &[
            "custom-external",
            "custom-revoke-0",
            "bar-layout",
            "bar-custom-1",
            "widget-edit",
            "custom-panel",
            "node-add",
            "node-type",
            "node-type-row",
            "node-confirm",
            "node-menu-3",
            "node-child",
            "node-type",
            "node-type-button",
            "node-action",
            "node-action-center",
            "node-confirm",
            "node-menu-3.1",
            "node-outdent",
            "node-menu-4",
            "node-indent",
            "node-edit-3.1",
            "node-style",
            "node-background",
            "color-picker-swatch-1",
        ],
    );
    app.press_key("escape").unwrap();
    app.wait_for("id:node-dialog").unwrap();
    press(&mut app, &["node-background"]);
    app.type_text("id:color-picker-hex", "").unwrap();
    app.press_key("ctrl+a").unwrap();
    app.type_text("id:color-picker-hex", "  aBc0").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for("id:color-picker-error").unwrap();
    app.type_text("id:color-picker-hex", "f9 ").unwrap();
    app.wait_for("#ABC0F9").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_gone("id:color-picker", WAIT).unwrap();
    app.wait_for("id:node-background >> text:#ABC0F9").unwrap();
    press(&mut app, &["node-confirm", "settings-save"]);
    let c = disk();
    assert!(c.widget_sources.is_empty() && !c.external_enabled);
    let row = &c.custom_widgets[1].panel[2];
    assert_eq!(row.kind, NodeKind::Row);
    assert_eq!(row.children[0].kind, NodeKind::Button);
    assert_eq!(row.children[0].action, WidgetAction::Center);
    assert_eq!(row.children[0].style.background.as_deref(), Some("#ABC0F9"));
    press(
        &mut app,
        &[
            "node-edit-3.1",
            "node-style",
            "node-reset",
            "node-cancel",
            "custom-basic",
            "nav.back",
            "bar-layout",
            "bar-custom-1",
            "widget-left",
            "widget-hide",
            "widget-edit",
            "settings-save",
        ],
    );
    assert!(
        !disk()
            .bar_zones()
            .concat()
            .contains(&Widget::Custom(copy.id))
    );
    app.set_viewport(Size::new(px(530.), px(850.))).unwrap();
    press(
        &mut app,
        &[
            "custom-manage",
            "custom-remove",
            "custom-delete-dialog >> id:cancel",
            "custom-remove",
            "custom-delete-dialog >> id:confirm",
            "settings-save",
        ],
    );
    assert_eq!(disk().custom_widgets.len(), 1);
    press(
        &mut app,
        &[
            "bar-library",
            "library-templates",
            "custom-monitor",
            "custom-panel",
        ],
    );
    app.wait_for_within("系统概况", WAIT).unwrap();
    press(&mut app, &["nav.back"]);
    press(
        &mut app,
        &[
            "bar-library",
            "library-templates",
            "custom-add",
            "nav.back",
            "settings-reload",
            "settings-discard >> id:confirm",
        ],
    );
    app.wait_for_within("已加载", WAIT).unwrap();
    press(
        &mut app,
        &[
            "bar-layout",
            "bar-custom-0",
            "widget-edit",
            "custom-manage",
            "custom-remove",
            "custom-delete-dialog >> id:confirm",
            "settings-save",
        ],
    );
    assert!(disk().custom_widgets.is_empty());
    app.on_open_dialog(vec![share.clone()]).unwrap();
    press(
        &mut app,
        &[
            "bar-library",
            "custom-import",
            "custom-basic",
            "settings-save",
        ],
    );
    assert!(!disk().custom_widgets[0].script_enabled);
    std::fs::write(share, "version = 'not a valid package'").unwrap();
    press(&mut app, &["nav.back", "bar-library", "custom-import"]);
    app.wait_for_within("组件分享包格式错误，请检查字段和动作", WAIT)
        .unwrap();
    press(&mut app, &["settings-save"]);
    assert_eq!(disk().custom_widgets.len(), 1);
    let packages = tmp.path().join("packages");
    std::fs::create_dir(&packages).unwrap();
    let file = packages.join("pulse.lattide");
    lattide_ext::archive::pack(&crate::studio::example().unwrap(), &file).unwrap();
    app.on_open_dialog(vec![packages.clone()]).unwrap();
    press(
        &mut app,
        &["bar-library", "packages-browse", "packages-cancel"],
    );
    assert_eq!(disk().custom_widgets.len(), 1);
    app.on_open_dialog(vec![packages.clone()]).unwrap();
    press(&mut app, &["packages-browse"]);
    app.wait_for_within("id:packages-accept", WAIT).unwrap();
    std::fs::write(&file, "broken").unwrap();
    press(&mut app, &["packages-accept"]);
    app.wait_for_within("id:packages-cancel", WAIT).unwrap();
    app.wait_for_within("id:packages-error", WAIT).unwrap();
    press(&mut app, &["packages-cancel"]);
    assert_eq!(disk().custom_widgets.len(), 1);
    std::fs::remove_file(&file).unwrap();
    lattide_ext::archive::pack(&crate::studio::example().unwrap(), &file).unwrap();
    app.on_open_dialog(vec![packages]).unwrap();
    press(
        &mut app,
        &[
            "packages-browse",
            "packages-accept",
            "tsx-show-sidebar",
            "settings-save",
        ],
    );
    let imported = disk();
    let pulse = imported.custom_widgets.last().unwrap();
    assert!(pulse.extension.is_some());
    assert!(!pulse.script_enabled);
    app.wait_for_within("id:tsx-run", WAIT).unwrap();
    press(&mut app, &["custom-actions"]);
    app.wait_for_gone("id:tsx-run", WAIT).unwrap();
    press(
        &mut app,
        &[
            "custom-data",
            "tsx-properties",
            "custom-manage",
            "custom-duplicate",
            "settings-save",
        ],
    );
    let copied = disk();
    assert_eq!(copied.custom_widgets.len(), 3);
    assert_eq!(copied.custom_widgets[2].extension, pulse.extension);
    assert!(!copied.custom_widgets[2].script_enabled);

    // Opening one package directly still creates a separate, disabled copy.
    app.on_open_dialog(vec![file]).unwrap();
    press(
        &mut app,
        &[
            "nav.back",
            "bar-library",
            "custom-import",
            "tsx-show-sidebar",
            "settings-save",
        ],
    );
    let direct = disk();
    assert_eq!(direct.custom_widgets.len(), 4);
    assert_eq!(direct.custom_widgets[3].extension, pulse.extension);
    assert!(!direct.custom_widgets[3].script_enabled);
}

#[component]
fn Compact() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("compact")
        .content(|| {
            let mut c = Config::parse(lattide_config::DEFAULT).unwrap();
            templates::create(&mut c, templates::Template::Monitor).unwrap();
            super::super::test_bar(signal(c))
        })
        .into_element()
}

#[test]
fn panel_keyboard_edit_cancel_and_return_to_the_same_entry() {
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Compact>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(488.), px(720.));
    let mut app = Headless::start(cfg).unwrap();
    press(
        &mut app,
        &[
            "bar-library",
            "library-edit-0",
            "custom-panel",
            "node-edit-2.2",
        ],
    );
    app.type_text("id:node-text", "临时").unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:node-dialog", WAIT).unwrap();
    app.press_key("shift+f10").unwrap();
    app.wait_for_within("id:node-up", WAIT).unwrap();
    app.press_key("escape").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("id:node-text", WAIT).unwrap();
    assert_eq!(
        app.screen().input_text("id:node-text").unwrap(),
        Some("{cpu} · {memory}")
    );
    press(&mut app, &["node-cancel", "node-add", "node-cancel"]);
    assert!(!app.shows("id:node-edit-6"));
}

#[test]
fn custom_controls_fit_the_narrow_detail_pane_and_preserve_the_instance() {
    let mut cfg = nsh_engine::EngineConfig::new(nsh_engine::Root::of::<Compact>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Windows;
    cfg.viewport = Size::new(px(488.), px(1400.));
    let mut app = Headless::start(cfg).unwrap();
    press(&mut app, &["bar-library", "library-edit-0"]);
    for hidden in [
        "bar-permissions",
        "bar-layout",
        "bar-library",
        "bar-appearance",
        "custom-export",
        "confirm",
    ] {
        app.wait_for_gone(&format!("id:{hidden}"), WAIT).unwrap();
    }
    press(&mut app, &["custom-manage"]);
    for id in [
        "custom-manage",
        "nav.back",
        "custom-select",
        "custom-script-tab",
        "custom-name",
        "custom-bind",
        "custom-width",
        "custom-remove",
    ] {
        let bounds = app
            .screen()
            .layout(&format!("id:{id}"))
            .unwrap()
            .unwrap()
            .bounds;
        assert!(
            bounds.origin.x.0 >= 0. && bounds.origin.x.0 + bounds.size.width.0 <= 488.,
            "{id} {bounds:?}"
        );
    }
    press(
        &mut app,
        &[
            "custom-bind",
            "custom-bind-clock",
            "custom-bind",
            "custom-bind-clock",
        ],
    );
    assert_eq!(
        app.screen().input_text("id:custom-label").unwrap(),
        Some("{cpu} · {memory}{clock}{clock}")
    );
    press(
        &mut app,
        &[
            "nav.back",
            "bar-library",
            "library-templates",
            "custom-add",
            "custom-select",
            "custom-select-option-0",
            "custom-panel",
            "node-edit-2.1",
            "node-icon",
            "node-icon-cloud",
            "node-confirm",
            "node-edit-2.2",
            "node-bind",
            "node-bind-time",
        ],
    );
    assert_eq!(
        app.screen().input_text("id:node-text").unwrap(),
        Some("{cpu} · {memory}{time}")
    );
    press(&mut app, &["node-confirm"]);
    app.right_click("id:node-edit-2.2").unwrap();
    press(
        &mut app,
        &[
            "node-up",
            "node-menu-2.1",
            "node-down",
            "node-menu-2.2",
            "node-remove",
            "node-menu-2.1",
            "node-outdent",
            "node-menu-3",
            "node-indent",
            "node-edit-2.1",
            "node-style",
            "node-foreground",
            "color-picker-cancel",
            "node-confirm",
            "custom-actions",
            "custom-scroll-up",
        ],
    );
    app.press_key("down").unwrap();
    app.press_key("enter").unwrap();
    app.wait_for_within("打开弹窗", WAIT).unwrap();
    press(
        &mut app,
        &[
            "nav.back",
            "bar-library",
            "library-templates",
            "custom-counter",
            "custom-script-tab",
            "custom-manage",
        ],
    );
    for id in [
        "custom-script",
        "custom-script-enabled",
        "custom-export",
        "custom-duplicate",
    ] {
        let bounds = app
            .screen()
            .layout(&format!("id:{id}"))
            .unwrap()
            .unwrap()
            .bounds;
        assert!(
            bounds.origin.x.0 >= 0. && bounds.origin.x.0 + bounds.size.width.0 <= 488.,
            "{id} {bounds:?}"
        );
    }
}
