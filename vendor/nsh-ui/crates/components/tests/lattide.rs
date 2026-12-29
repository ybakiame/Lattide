#[path = "lattide/page.rs"]
mod page;

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{TextScale, default_palette};

#[component]
fn Board() -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("board")
        .content(move || {
            global::<TextScale>().set(TextScale(1.25));
            page::board(move || p, false, false)
        })
}

#[component]
fn Rule() -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("editor")
        .content(move || {
            global::<TextScale>().set(TextScale(1.25));
            page::rule(move || p, false, false)
        })
}

fn start(root: Root, width: f32, height: f32) -> Result<Headless, String> {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(width), px(height));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render()?;
    Ok(app)
}

fn bounds(app: &Headless, id: &str) -> Result<Bounds<Points>, String> {
    Ok(app.screen().layout(id)?.unwrap().bounds)
}

#[test]
fn board_reflows_in_place_and_drops_across_both_rows() -> Result<(), String> {
    let mut app = start(Root::of::<Board>(), 760., 760.)?;
    let title = "id:widget.title";
    let media = "id:widget.media";
    app.wait_for(title)?;
    let id = app.screen().id(title)?;
    assert_eq!(bounds(&app, title)?.origin.y, bounds(&app, media)?.origin.y);
    app.set_viewport(Size::new(px(390.), px(760.)))?;
    let source = bounds(&app, title)?;
    let target = bounds(&app, media)?;
    assert!(source.size.width.0 > 120. && target.origin.y > source.origin.y);
    assert_eq!(app.screen().id(title)?, id);
    let drag = Point::new(
        target.origin.x - source.origin.x,
        target.origin.y - source.origin.y,
    );
    app.drag(title, drag, Default::default())?;
    assert_eq!(
        app.screen().accessibility(Some(title))?.unwrap().name,
        "右区 · 窗口标题"
    );
    let at = bounds(&app, title)?;
    app.drag(
        title,
        Point::new(source.origin.x - at.origin.x, source.origin.y - at.origin.y),
        Default::default(),
    )?;
    assert_eq!(
        app.screen().accessibility(Some(title))?.unwrap().name,
        "中区 · 窗口标题"
    );
    Ok(())
}

#[test]
fn board_context_menu_follows_the_moved_item() -> Result<(), String> {
    let mut app = start(Root::of::<Board>(), 390., 760.)?;
    let item = "id:widget.launcher";
    app.wait_for(item)?;
    app.press_key("tab")?;
    app.press_key("shift+f10")?;
    app.wait_for("id:move.right")?;
    app.press("id:move.right")?;
    app.wait_for("role:button[右区 · 启动器]")?;
    app.press_key("shift+f10")?;
    app.wait_for("id:move.left")?;
    assert!(!app.screen().enabled("id:move.right")?);
    app.press_key("escape")?;
    app.right_click(item)?;
    app.wait_for("id:move.left")?;
    app.press("id:move.left")?;
    app.wait_for("role:button[左区 · 启动器]")
}

#[test]
fn wide_window_uses_dialog_width_and_returns_focus() -> Result<(), String> {
    let mut app = start(Root::of::<Rule>(), 1080., 760.)?;
    app.wait_for("id:rule.open")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:rule.title")?;
    let label = bounds(&app, "text:窗口标题包含的文字")?;
    let input = bounds(&app, "id:rule.title")?;
    assert!(
        input.origin.y > label.origin.y && input.origin.x == label.origin.x,
        "{label:?} {input:?}"
    );
    app.type_text("id:rule.title", "项目")?;
    app.press("id:rule.effects")?;
    app.wait_for("id:effect.shadow")?;
    app.press("id:rule.match")?;
    assert_eq!(app.screen().input_text("id:rule.title")?, Some("项目"));
    app.press_key("escape")?;
    app.wait_for_gone("id:rule.editor", std::time::Duration::from_secs(1))?;
    app.press_key("enter")?;
    app.wait_for("id:rule.title")?;
    assert_eq!(app.screen().input_text("id:rule.title")?, Some(""));
    Ok(())
}

#[test]
fn short_editor_keeps_tabs_and_actions_fixed_and_resets_body() -> Result<(), String> {
    let mut app = start(Root::of::<Rule>(), 390., 360.)?;
    app.wait_for("id:rule.open")?;
    app.press("id:rule.open")?;
    app.wait_for("id:rule.exe")?;
    let tab = bounds(&app, "id:rule.effects")?;
    let ok = bounds(&app, "id:rule.apply")?;
    let top = bounds(&app, "id:rule.exe")?.origin.y;
    app.scroll("id:dialog-body", px(175.))?;
    assert!(bounds(&app, "id:rule.exe")?.origin.y < top);
    assert_eq!(bounds(&app, "id:rule.effects")?, tab);
    assert_eq!(bounds(&app, "id:rule.apply")?, ok);
    app.press("id:rule.effects")?;
    assert!(!app.screen().layout("id:effect.border")?.unwrap().clipped);
    app.press("id:rule.match")?;
    assert_eq!(bounds(&app, "id:rule.exe")?.origin.y, top);
    Ok(())
}

#[component]
fn SmallEditor() -> impl IntoElement {
    use nsh_ui_components::{chrome, setting::numeric_row_named};
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("editor")
        .content(move || {
            global::<TextScale>().set(TextScale(1.25));
            let p = move || palette;
            chrome::editor_dialog(
                p,
                "compact.editor",
                "窗口过渡",
                numeric_row_named(
                    p,
                    "window.duration",
                    "切换工作区时的过渡时长",
                    (0., 1000., 5.),
                    " ms",
                    || 175.,
                    |_| {},
                ),
                nsh_ui_components::button::button(p, "关闭"),
                || {},
            )
        })
}

#[test]
fn fixed_width_slider_yields_to_long_label_in_a_small_dialog() -> Result<(), String> {
    let mut app = start(Root::of::<SmallEditor>(), 1080., 760.)?;
    let slider = "id:window.duration";
    app.wait_for(slider)?;
    let label = bounds(&app, "text:切换工作区时的过渡时长")?;
    let field = bounds(&app, slider)?;
    assert!(
        field.size.width.0 > nsh_ui_components::scale::SLIDER_FIELD
            && field.origin.x == label.origin.x
            && field.origin.y >= label.origin.y + label.size.height,
        "{label:?} {field:?}"
    );
    assert!(!app.screen().layout(slider)?.unwrap().clipped);
    Ok(())
}
