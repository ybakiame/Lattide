#[path = "precept/page.rs"]
mod page;

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{default_palette, scale};

#[component]
fn Settings() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("settings")
        .content(move || page::frame(move || palette, page::Page::Limits, false, false))
}

fn start(width: f32) -> Result<Headless, String> {
    let mut app = start_root(Root::of::<Settings>(), width)?;
    app.wait_for("id:limits.sessions")?;
    Ok(app)
}

fn start_root(root: Root, width: f32) -> Result<Headless, String> {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(width), px(760.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    Ok(app)
}
fn bounds(app: &Headless, id: &str) -> Result<Bounds<Points>, String> {
    Ok(app
        .screen()
        .layout(id)?
        .ok_or_else(|| id.to_owned())?
        .bounds)
}
fn name(app: &Headless, id: &str) -> Result<String, String> {
    Ok(app
        .screen()
        .accessibility(Some(id))?
        .ok_or_else(|| id.to_owned())?
        .name)
}

#[test]
fn pane_width_reflows_fields_and_status_without_replacing_the_draft() -> Result<(), String> {
    let mut app = start(700.)?;
    let field = "id:limits.sessions";
    let id = app.screen().id(field)?;
    app.clear(field)?;
    app.type_text(field, "42")?;
    for (width, stacked) in [(700., true), (700., false), (390., true)] {
        if !stacked {
            app.press("id:sidebar.toggle")?;
        }
        app.set_viewport(Size::new(px(width), px(760.)))?;
        let label = bounds(&app, "text:每个项目保留的会话数（1–200）")?;
        let input = bounds(&app, field)?;
        let status = bounds(&app, "text:有未保存的更改")?;
        let save = bounds(&app, "id:limits.save")?;
        assert_eq!(
            input.origin.x == label.origin.x,
            stacked,
            "{label:?} {input:?}"
        );
        assert_eq!(
            save.origin.y >= status.origin.y + status.size.height,
            stacked,
            "{status:?} {save:?}"
        );
        assert_eq!(app.screen().id(field)?, id);
        assert_eq!(app.screen().input_text(field)?, Some("42"));
    }
    app.press("id:limits.save")?;
    assert!(!app.screen().enabled("id:limits.save")?);
    Ok(())
}

#[test]
fn locale_preserves_selection_limit_and_validation() -> Result<(), String> {
    let mut app = start(1024.)?;
    let field = "id:limits.sessions";
    let id = app.screen().id(field)?;
    let nav = app.screen().id("id:nav.settings")?;
    app.clear(field)?;
    app.type_text(field, "2019")?;
    assert_eq!(app.screen().input_text(field)?, Some("201"));
    assert!(app.screen().accessibility_state(field)?.invalid);
    assert!(!app.screen().enabled("id:limits.save")?);
    app.press_key("ctrl+a")?;
    app.press_key("f6")?;
    assert_eq!(app.screen().id(field)?, id);
    assert_eq!(app.screen().id("id:nav.settings")?, nav);
    assert_eq!(name(&app, "id:nav.settings")?, "Settings");
    assert_eq!(name(&app, field)?, "Sessions kept per project (1–200)");
    assert_eq!(
        app.screen()
            .accessibility(Some(field))?
            .unwrap()
            .description
            .as_deref(),
        Some("Enter a whole number from 1 to 200.")
    );
    app.press_key("7")?;
    assert_eq!(app.screen().input_text(field)?, Some("7"));
    assert!(app.screen().enabled("id:limits.save")?);
    Ok(())
}

#[test]
fn review_distinguishes_unknown_zero_and_positive_without_remount() -> Result<(), String> {
    let mut app = start(700.)?;
    let tab = "id:review.scope.project";
    assert!(app.screen().accessibility(Some(tab))?.is_none());
    app.press("id:nav.review")?;
    app.wait_for(tab)?;
    assert!(
        app.screen()
            .accessibility(Some("id:limits.sessions"))?
            .is_none()
    );
    let id = app.screen().id(tab)?;
    for expected in ["本项目", "本项目 0", "本项目 1"] {
        assert_eq!(app.screen().id(tab)?, id);
        assert_eq!(name(&app, tab)?, expected);
        assert!(app.screen().selected(tab)?);
        app.press("id:review.refresh")?;
    }
    assert_eq!(name(&app, tab)?, "本项目");
    // Pointer activation clears desktop key focus. Traverse three destinations,
    // the sidebar toggle, locale and refresh, then the single tab-list stop.
    for _ in 0..7 {
        app.press_key("tab")?;
    }
    app.press_key("right")?;
    assert!(app.screen().selected("id:review.scope.personal")?);
    app.press("id:nav.settings")?;
    assert!(app.screen().accessibility(Some(tab))?.is_none());
    Ok(())
}

#[test]
fn menu_opens_masked_and_multiline_controls() -> Result<(), String> {
    let mut app = start(390.)?;
    let pass = "id:sync.export.password";
    let text = "id:sync.manual.value";
    app.press("id:nav.menu")?;
    app.press("id:menu.nav.sync")?;
    app.wait_for(pass)?;
    let id = app.screen().id(pass)?;
    for label in ["导出口令", "Export password"] {
        let node = app.screen().accessibility(Some(pass))?.unwrap();
        assert_eq!(node.name, label);
        assert_eq!(app.screen().id(pass)?, id);
        assert!(!node.value.unwrap_or_default().contains("sample-only"));
        assert!(app.screen().accessibility(Some(text))?.unwrap().multiline);
        assert!(bounds(&app, text)?.size.height.0 > 2. * bounds(&app, pass)?.size.height.0);
        app.press("id:locale")?;
    }
    app.type_text(text, "one")?;
    app.press_key("enter")?;
    app.press_key("2")?;
    assert_eq!(app.screen().input_text(text)?, Some("one\n2"));
    Ok(())
}

#[component]
fn Nested() -> impl IntoElement {
    let width = |id| {
        view()
            .test_id(id)
            .child(text(|| format!("{:.0}", scale::content_width())))
    };
    nsh_core::element::desktop::window()
        .id("nested")
        .content(move || {
            scale::content_pane(move || {
                view()
                    .size_full()
                    .child(width("outer"))
                    .child(
                        view()
                            .w(px(scale::DIALOG))
                            .flex_1()
                            .child(scale::content_pane(move || width("inner"))),
                    )
                    .child(width("sibling"))
            })
        })
}

#[test]
fn nested_pane_does_not_change_its_siblings() -> Result<(), String> {
    let mut cfg = EngineConfig::new(Root::of::<Nested>());
    cfg.viewport = Size::new(px(1024.), px(760.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    app.wait_for("id:inner >> text:440")?;
    app.wait_for("id:outer >> text:1024")?;
    app.wait_for("id:sibling >> text:1024")
}

#[component]
fn ScopedHost() -> impl IntoElement {
    use nsh_ui_components::{button::nav_button_named, icon::icons, nav};
    let palette = default_palette();
    let p = move || palette;
    nsh_core::element::desktop::window()
        .id("scoped")
        .content(move || {
            let active = signal(false);
            let refresh = signal(0usize);
            let reads = signal(0usize);
            let link = nav_button_named(
                p,
                "page.toggle",
                "Review",
                icons::LIST_TODO,
                move || active.get(),
                move || active.update(|v| *v = !*v),
            );
            on_key("f5", move |_| refresh.update(|n| *n += 1));
            view()
                .size_full()
                .flex_row()
                .child(
                    view()
                        .w(px(scale::SIDEBAR_DEFAULT))
                        .child(nav::sidebar(p, link)),
                )
                .child(scale::content_pane(move || {
                    view()
                        .child(text(move || format!("Reads {}", reads.get())))
                        .child(when(
                            move || active.get(),
                            move || {
                                effect(move || {
                                    refresh.get();
                                    reads.update(|n| *n += 1);
                                });
                                text("Review body")
                            },
                        ))
                }))
        })
}

#[test]
fn sidebar_does_not_keep_the_inactive_pages_observer_alive() -> Result<(), String> {
    let mut app = start_root(Root::of::<ScopedHost>(), 700.)?;
    app.wait_for("id:page.toggle")?;
    app.press_key("f5")?;
    app.wait_for("text:Reads 0")?;
    app.press("id:page.toggle")?;
    app.wait_for("text:Reads 1")?;
    app.press_key("f5")?;
    app.wait_for("text:Reads 2")?;
    app.press("id:page.toggle")?;
    app.press_key("f5")?;
    app.wait_for("text:Reads 2")
}

#[component]
fn Dialog() -> impl IntoElement {
    use nsh_ui_components::{
        button::button,
        chrome, form,
        input::input,
        status::{BadgeTone, action_bar},
    };
    let palette = default_palette();
    let p = move || palette;
    nsh_core::element::desktop::window()
        .id("dialog")
        .content(move || {
            chrome::editor_dialog(
                p,
                "project",
                "Add project",
                form::aligned_row(
                    p,
                    "Project name",
                    || None,
                    input(p, "Project name").test_id("project.name"),
                    || None,
                ),
                scale::content_pane(move || {
                    action_bar(
                        p,
                        "New project",
                        || BadgeTone::Neutral,
                        view(),
                        button(p, "Add").test_id("project.add"),
                    )
                }),
                || {},
            )
        })
}

#[test]
fn dialog_footer_uses_its_own_pane_inside_a_wide_window() -> Result<(), String> {
    let mut app = start_root(Root::of::<Dialog>(), 1080.)?;
    app.wait_for("id:project.add")?;
    let title = bounds(&app, "text:Project name")?;
    let input = bounds(&app, "id:project.name")?;
    let status = bounds(&app, "text:New project")?;
    let action = bounds(&app, "id:project.add")?;
    assert!(input.origin.y >= title.origin.y + title.size.height);
    assert!(action.origin.y >= status.origin.y + status.size.height);
    assert!(action.size.width.0 > 0. && !app.screen().layout("id:project.add")?.unwrap().clipped);
    Ok(())
}
