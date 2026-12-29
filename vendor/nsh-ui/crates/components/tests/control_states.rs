use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{
    button::button,
    default_palette,
    form::{Choice, SelectItem},
    input::input,
    scale::ControlSize,
};

#[component]
fn Controls() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("controls")
        .content(|| {
            let colors = default_palette();
            let p = move || colors;
            let saving = signal(false);
            let busy = move || saving.get();
            view()
                .children(
                    [
                        ControlSize::Compact,
                        ControlSize::Regular,
                        ControlSize::Large,
                    ]
                    .into_iter()
                    .enumerate()
                    .map(move |(i, size)| {
                        view()
                            .flex_row()
                            .items_center()
                            .child(
                                input(p, "Name")
                                    .test_id(format!("name-{i}"))
                                    .size(size)
                                    .disabled(busy),
                            )
                            .child(
                                Choice::new(format!("layout-{i}"), "Layout")
                                    .size(size)
                                    .disabled(busy)
                                    .render(
                                        p,
                                        || vec![SelectItem::new("all", "All")],
                                        || "all".into(),
                                        |_| {},
                                    ),
                            )
                            .child(
                                button(p, "Save")
                                    .test_id(format!("save-{i}"))
                                    .size(size)
                                    .loading(busy, "Saving…")
                                    .on_press(move || saving.set(true)),
                            )
                    }),
                )
                .child(
                    button(p, "Finish")
                        .test_id("finish")
                        .on_press(move || saving.set(false)),
                )
        })
        .into_element()
}

#[test]
fn peers_align_and_loading_suspends_the_form() -> Result<(), String> {
    let mut cfg = EngineConfig::new(Root::of::<Controls>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(800.), px(500.));
    let mut app = Headless::start(cfg).unwrap();
    app.wait_for("id:save-2")?;
    for (i, height) in [28., 36., 48.].into_iter().enumerate() {
        for name in ["name", "layout", "save"] {
            let id = format!("id:{name}-{i}");
            let bounds = app.screen().layout(&id)?.unwrap().bounds;
            assert_eq!(bounds.size.height, px(height), "{id}");
        }
    }
    app.press("id:save-1")?;
    app.wait_for("id:save-1 >> text:Saving…")?;
    let save = app.screen().accessibility(Some("id:save-1"))?.unwrap();
    assert!(save.busy && save.disabled);
    assert_eq!(save.name, "Saving…");
    assert!(!app.screen().enabled("id:name-1")?);
    assert!(!app.screen().enabled("id:layout-1")?);
    app.press("id:finish")?;
    app.wait_for("id:save-1 >> text:Save")?;
    assert!(!app.screen().accessibility_state("id:save-1")?.busy);
    assert!(app.screen().enabled("id:save-1")?);
    Ok(())
}

#[component]
fn Peers() -> impl IntoElement {
    use nsh_ui_components::{chip, keycap, scale::Density, search, setting};
    let colors = default_palette();
    let p = move || colors;
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            view()
                .items_start()
                .child(
                    setting::option_group(p)
                        .test_id("group")
                        .child(setting::option_button(
                            p,
                            "option",
                            "Choice",
                            || true,
                            || {},
                        )),
                )
                .child(chip::chip(p, "Filter", || ControlSize::Compact.radius()).test_id("chip"))
                .child(search::result_row(p, "Result", || false, || false, None).test_id("result"))
                .child(
                    keycap::shortcut_row(p, "Save", || false, || None, "Unset").test_id("shortcut"),
                )
                .children(Density::ALL.map(move |density| {
                    button(p, density.id())
                        .test_id(density.id())
                        .on_press(move || global::<Density>().set(density))
                }))
        })
        .into_element()
}

#[test]
fn changing_density_resizes_existing_controls_in_place() -> Result<(), String> {
    use nsh_ui_components::scale::Density;
    let mut cfg = EngineConfig::new(Root::of::<Peers>());
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    let mut app = Headless::start(cfg).unwrap();
    app.wait_for("id:chip")?;
    for density in Density::ALL {
        app.press(&format!("id:{}", density.id()))?;
        let m = density.metrics();
        for (name, height) in [
            ("group", m.regular),
            ("chip", m.action),
            ("result", m.regular),
            ("shortcut", m.regular),
        ] {
            let layout = app.screen().layout(&format!("id:{name}"))?.unwrap();
            assert_eq!(layout.bounds.size.height, px(height), "{name} {density:?}");
        }
    }
    Ok(())
}
