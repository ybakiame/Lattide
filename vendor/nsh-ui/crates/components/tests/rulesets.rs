#[path = "rulesets/page.rs"]
mod page;

use nsh_core::{Checked, prelude::*};
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::{TextScale, default_palette};
use std::time::Duration;

#[component]
fn Rules() -> impl IntoElement {
    window_page(page::Scene::List, false)
}

#[component]
fn Empty() -> impl IntoElement {
    window_page(page::Scene::Empty, false)
}

#[component]
fn Large() -> impl IntoElement {
    window_page(page::Scene::List, true)
}

fn window_page(scene: page::Scene, large: bool) -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            if large {
                global::<TextScale>().set(TextScale(1.25));
            }
            page::page(move || p, scene)
        })
        .into_element()
}

fn start(root: Root, width: f32) -> Headless {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(width), px(660.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render().unwrap();
    app
}

fn checked(app: &Headless, id: &str) -> Result<Checked, String> {
    Ok(app.screen().accessibility_state(id)?.checked.unwrap())
}

#[test]
fn numeric_sort_and_filtered_selection_keep_stable_identity() -> Result<(), String> {
    let mut app = start(Root::of::<Rules>(), 760.);
    app.wait_for("id:select-visible")?;
    let y = |app: &Headless, id| -> Result<_, String> {
        Ok(app.screen().layout(id)?.unwrap().bounds.origin.y)
    };
    assert!(y(&app, "id:rule-4")? < y(&app, "id:rule-2")?);
    assert!(!app.screen().enabled("id:select-6")?);
    app.press("id:select-4")?;
    assert_eq!(checked(&app, "id:select-visible")?, Checked::Mixed);
    app.press("id:sort-size")?;
    assert!(y(&app, "id:rule-4")? > y(&app, "id:rule-2")?);
    assert_eq!(checked(&app, "id:select-4")?, Checked::True);
    app.press("id:select-visible")?;
    app.wait_for("已选 8 项，共 16 项")?;
    app.type_text("id:query", "DEV")?;
    app.wait_for("已选 2 项，共 3 项")?;
    assert_eq!(checked(&app, "id:select-visible")?, Checked::True);
    assert_eq!(checked(&app, "id:select-13")?, Checked::False);
    app.press("id:sort-name")?;
    app.press("id:batch")?;
    app.wait_for("正在更新 2 项…")?;
    assert!(!app.screen().enabled("id:batch")?);
    assert!(app.screen().accessibility_state("id:batch")?.busy);
    app.clear("id:query")?;
    app.wait_for("已更新 2 项，当前显示 16 项")?;
    for i in [1, 4] {
        app.wait_for(&format!("id:rule-{i} >> text:已缓存"))?;
    }
    app.wait_for("id:rule-0 >> text:可更新")?;
    assert_eq!(checked(&app, "id:select-visible")?, Checked::False);
    Ok(())
}

#[test]
fn filtering_to_empty_can_recover_and_removes_hidden_selections() -> Result<(), String> {
    let mut app = start(Root::of::<Rules>(), 760.);
    app.wait_for("id:query")?;
    app.press("id:select-0")?;
    app.press("id:filter")?;
    app.press("id:filter-local")?;
    app.wait_for("共 2 项，0 项可更新")?;
    for id in ["id:batch", "id:select-visible", "id:select-8"] {
        assert!(!app.screen().enabled(id)?);
    }
    app.type_text("id:query", "DEV")?;
    app.wait_for("没有匹配的规则集")?;
    app.press("id:clear")?;
    app.wait_for("id:filter >> text:全部状态")?;
    assert_eq!(checked(&app, "id:select-0")?, Checked::False);
    app.type_text("id:query", "镜像")?;
    app.wait_for("共 2 项，1 项可更新")
}

#[test]
fn keyboard_context_menu_is_scoped_to_one_row() -> Result<(), String> {
    let mut app = start(Root::of::<Rules>(), 760.);
    app.wait_for("id:query")?;
    app.type_text("id:query", "dev")?;
    app.wait_for("id:select-4")?;
    // Filter, select all, Name, Size and the first eligible row.
    for _ in 0..5 {
        app.press_key("tab")?;
    }
    app.press_key("space")?;
    assert_eq!(checked(&app, "id:select-4")?, Checked::True);
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press_key("shift+f10")?;
    app.wait_for("id:menu-update")
        .map_err(|e| format!("first opening: {e}"))?;
    app.press_key("escape")?;
    app.wait_for_gone("id:menu-update", Duration::from_secs(1))?;
    app.press_key("shift+f10")?;
    app.wait_for("id:menu-update")
        .map_err(|e| format!("reopening: {e}"))?;
    app.press("id:menu-update")?;
    app.wait_for("id:rule-1 >> text:已缓存")?;
    assert_eq!(checked(&app, "id:select-4")?, Checked::True);
    assert!(app.screen().enabled("id:batch")?);
    app.press("id:deselect")?;
    assert!(!app.screen().enabled("id:batch")?);
    Ok(())
}

#[test]
fn initial_load_and_refresh_keep_distinct_states() -> Result<(), String> {
    let mut app = start(Root::of::<Empty>(), 760.);
    app.wait_for("id:load")?;
    app.press("id:load")?;
    app.wait_for("正在读取规则集…")?;
    assert!(!app.screen().matches("没有匹配的规则集")?);
    app.wait_for("id:select-0")?;
    app.press("id:select-0")?;
    app.press("id:refresh")?;
    app.wait_for("id:refresh >> text:刷新中")?;
    assert_eq!(checked(&app, "id:select-0")?, Checked::True);
    assert!(!app.screen().enabled("id:batch")?);
    app.wait_for("id:refresh >> text:刷新")?;
    assert!(app.screen().enabled("id:batch")?);
    Ok(())
}

#[test]
fn narrow_rows_retain_details_and_fixed_header() -> Result<(), String> {
    let mut app = start(Root::of::<Large>(), 390.);
    app.wait_for("id:rule-4")?;
    for id in [
        "id:select-4",
        "id:inspect-4",
        "id:sort-size",
        "id:filter",
        "id:batch",
    ] {
        let layout = app.screen().layout(id)?.unwrap();
        assert!(!layout.clipped, "{id} {layout:?}");
    }
    app.press("id:inspect-4")?;
    app.wait_for("id:rule-details >> text:dev-mirrors")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:rule-details", Duration::from_secs(1))?;
    let before = app.screen().layout("id:rule-columns")?.unwrap().bounds;
    app.scroll("id:rule-body", px(200.))?;
    assert_eq!(
        app.screen().layout("id:rule-columns")?.unwrap().bounds,
        before
    );
    app.press("id:sort-size")?;
    assert!(!app.screen().layout("id:rule-8")?.unwrap().clipped);
    Ok(())
}

#[test]
fn selection_rejects_out_of_scope_keys_and_never_restores_hidden_ones() {
    use nsh_ui_components::table::RowSelection;
    let mut selection = RowSelection::new(["a", "b", "b"]);
    selection.set("outside", true);
    assert_eq!(selection.header_state(), Checked::False);
    selection.set_all(true);
    let batch = selection.selected().clone();
    selection.reconcile(["b", "c"]);
    assert_eq!(selection.header_state(), Checked::Mixed);
    selection.reconcile(["a", "b", "c"]);
    assert_eq!(
        selection.selected().iter().copied().collect::<Vec<_>>(),
        ["b"]
    );
    assert_eq!(batch.into_iter().collect::<Vec<_>>(), ["a", "b"]);
    selection.reconcile([]);
    assert_eq!(selection.header_state(), Checked::False);
}

#[test]
fn updating_the_last_matches_explains_why_the_list_emptied() -> Result<(), String> {
    let mut app = start(Root::of::<Rules>(), 760.);
    app.wait_for("id:query")?;
    app.type_text("id:query", "dev")?;
    app.press("id:filter")?;
    app.press("id:filter-ready")?;
    app.wait_for("共 2 项，2 项可更新")?;
    app.press("id:select-visible")?;
    app.press("id:batch")?;
    app.wait_for("已更新 2 项，当前范围内没有待更新的规则集")?;
    assert!(!app.screen().matches("id:reset-filters")?);
    assert!(!app.screen().matches("id:batch")?);
    app.press("id:clear")?;
    app.wait_for("共 16 项，6 项可更新")?;
    app.wait_for("id:rule-1 >> text:已缓存")
}
