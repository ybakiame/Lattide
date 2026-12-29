#[path = "workspaces/page.rs"]
mod page;
#[path = "rulesets/page.rs"]
mod rulesets;
#[path = "workspaces/shell.rs"]
mod shell;
#[path = "workspaces/subscription.rs"]
mod subscription;
#[path = "workspaces/subscription_checks.rs"]
mod subscription_checks;
#[path = "workspaces/timing.rs"]
mod timing;

use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use nsh_ui_components::default_palette;

#[component]
fn Workspaces() -> impl IntoElement {
    window_page(page::Scene::List)
}
#[component]
fn LongList() -> impl IntoElement {
    window_page(page::Scene::Long)
}
#[component]
fn Editor() -> impl IntoElement {
    window_page(page::Scene::Editor { name: None })
}
#[component]
fn Invalid() -> impl IntoElement {
    window_page(page::Scene::Editor {
        name: Some("项目资料 "),
    })
}

#[component]
fn Changed() -> impl IntoElement {
    window_page(page::Scene::Changed)
}
#[component]
fn Empty() -> impl IntoElement {
    window_page(page::Scene::Empty)
}

fn window_page(scene: page::Scene) -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || page::page(move || p, scene))
        .into_element()
}

fn start(root: Root, width: f32) -> Headless {
    let mut cfg = EngineConfig::new(root);
    cfg.environment.idiom = nsh_core::platform::Idiom::Desktop;
    cfg.environment.os = nsh_core::platform::Os::Linux;
    cfg.viewport = Size::new(px(width), px(680.));
    let mut app = Headless::start(cfg).unwrap();
    app.first_render().unwrap();
    app
}

#[test]
fn edits_stay_local_until_confirmed() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 760.);
    app.wait_for("id:edit-0")?;
    app.press("id:edit-0")?;
    app.wait_for("id:name")?;
    app.type_text("id:name", "测试")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    app.press("id:edit-0")?;
    app.wait_for("id:name")?;
    assert_eq!(app.screen().input_text("id:name")?, Some("开发"));
    app.press("id:layout")?;
    app.press("id:layout-adaptive")?;
    app.type_text("id:name", "工作")?;
    app.press("id:commit")?;
    app.wait_for("id:workspaces >> text:工作")?;
    app.press("id:edit-0")?;
    app.wait_for("id:layout >> text:智能填充")
}

#[test]
fn nested_escape_and_keyboard_focus_return_to_the_row() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 760.);
    app.wait_for("id:all")?;
    app.press_key("tab")?;
    app.press_key("end")?;
    app.wait_for_gone("id:edit-3", std::time::Duration::from_secs(1))?;
    assert!(app.screen().selected("id:custom")?);
    assert!(!app.screen().matches("id:edit-3")?);
    app.press_key("home")?;
    app.wait_for("id:edit-3")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:name")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:layout-global")?;
    app.press_key("down")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:layout-global", std::time::Duration::from_secs(1))?;
    app.wait_for("id:layout >> text:连续")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    app.press_key("enter")?;
    app.wait_for("id:name")
}

#[test]
fn invalid_names_are_explained_and_block_commit() -> Result<(), String> {
    let mut app = start(Root::of::<Invalid>(), 390.);
    app.wait_for("请去掉名称首尾的空格")?;
    assert!(app.screen().accessibility_state("id:name")?.invalid);
    assert_eq!(
        app.screen()
            .accessibility_description("id:name")?
            .as_deref(),
        Some("请去掉名称首尾的空格")
    );
    assert!(!app.screen().enabled("id:commit")?);
    app.press_key("enter")?;
    app.wait_for("id:editor")?;
    app.clear("id:name")?;
    app.type_text("id:name", &"甲".repeat(25))?;
    app.wait_for("名称不能超过 24 个字符")?;
    app.clear("id:name")?;
    app.type_text("id:name", &"甲".repeat(24))?;
    app.wait_for("留空时显示工作区编号")?;
    assert!(app.screen().enabled("id:commit")?);
    app.press_key("enter")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    app.wait_for(&"甲".repeat(24))
}

#[test]
fn table_semantics_and_narrow_editor_geometry() -> Result<(), String> {
    let mut app = start(Root::of::<LongList>(), 390.);
    app.wait_for("id:workspaces")?;
    let tree = app.screen().accessibility(Some("id:workspaces"))?.unwrap();
    assert_eq!(tree.role, Some(AccessibilityRole::Table));
    assert_eq!(tree.children.len(), 10);
    assert_eq!(
        tree.children[0].children[0].role,
        Some(AccessibilityRole::ColumnHeader)
    );
    assert!(!app.screen().layout("id:edit-0")?.unwrap().clipped);
    let mut app = start(Root::of::<Editor>(), 390.);
    app.wait_for("id:layout")?;
    for id in ["id:name", "id:layout", "id:commit", "id:cancel"] {
        let layout = app.screen().layout(id)?.unwrap();
        assert!(!layout.clipped, "{id} {layout:?}");
        assert_eq!(layout.bounds.size.height, px(36.), "{id}");
    }
    Ok(())
}

#[test]
fn unchanged_names_cannot_submit_and_undo_restores_each_revision() -> Result<(), String> {
    let mut app = start(Root::of::<Changed>(), 760.);
    app.wait_for("id:undo")?;
    let row_height = |app: &Headless, id| -> Result<_, String> {
        Ok(app.screen().layout(id)?.unwrap().bounds.size.height)
    };
    assert_eq!(row_height(&app, "id:row-1")?, row_height(&app, "id:row-0")?);
    app.press("id:edit-1")?;
    app.wait_for("id:name")?;
    assert!(!app.screen().enabled("id:commit")?);
    app.press_key("enter")?;
    app.wait_for("id:editor")?;
    app.type_text("id:name", "原型")?;
    app.wait_for("id:editor >> text:2 / 24")?;
    assert_eq!(app.screen().input_text("id:name")?, Some("原型"));
    app.press_key("enter")?;
    app.wait_for("id:row-1 >> text:原型")?;
    app.wait_for("1 个工作区有未保存的更改")?;
    app.press("id:undo")?;
    app.wait_for("id:row-1 >> text:设计资料")?;
    app.press("id:undo")?;
    app.wait_for_gone("id:undo", std::time::Duration::from_secs(1))?;
    app.wait_for("id:row-1 >> text:资料查阅")?;
    app.wait_for("id:row-1 >> text:翻页")?;
    app.press_key("end")?;
    assert!(app.screen().selected("id:custom")?);
    Ok(())
}

#[test]
fn empty_filter_and_disappearing_row_keep_keyboard_navigation() -> Result<(), String> {
    let mut app = start(Root::of::<Empty>(), 390.);
    app.wait_for("id:show-all")?;
    app.press("id:show-all")?;
    app.wait_for("id:edit-3")?;
    app.press("id:edit-3")?;
    app.wait_for("id:name")?;
    app.type_text("id:name", "项目")?;
    app.press("id:commit")?;
    app.wait_for("id:row-3 >> text:项目")?;
    app.press("id:custom")?;
    app.wait_for_gone("id:edit-0", std::time::Duration::from_secs(1))?;
    app.press("id:edit-3")?;
    app.wait_for("id:name")?;
    app.clear("id:name")?;
    app.press("id:commit")?;
    app.wait_for("id:show-all")?;
    assert!(!app.screen().matches("id:undo")?);
    app.press_key("home")?;
    app.wait_for("id:edit-3")?;
    assert!(app.screen().selected("id:all")?);
    Ok(())
}

#[test]
fn short_windows_scroll_only_rows_and_filter_from_the_top() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 390.);
    app.set_viewport(Size::new(px(390.), px(340.)))?;
    app.wait_for("id:rows")?;
    let y = |app: &Headless, id| -> Result<_, String> {
        Ok(app.screen().layout(id)?.unwrap().bounds.origin.y)
    };
    let top = y(&app, "id:columns")?;
    let first = y(&app, "id:row-0")?;
    app.scroll("id:rows", px(240.))?;
    assert_eq!(y(&app, "id:columns")?, top);
    assert!(y(&app, "id:row-0")? < first);
    app.press("id:custom")?;
    app.wait_for_gone("id:edit-3", std::time::Duration::from_secs(1))?;
    assert_eq!(y(&app, "id:row-0")?, first);
    Ok(())
}

#[component]
fn Compare() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || page::compare(move || palette, page::Scene::Changed))
        .into_element()
}

#[test]
fn switching_shape_and_density_preserves_the_draft_and_the_filter() -> Result<(), String> {
    use nsh_ui_components::scale::{Density, VisualStyle};
    let mut app = start(Root::of::<Compare>(), 760.);
    app.wait_for("id:custom")?;
    app.press("id:custom")?;
    app.wait_for_gone("id:edit-3", std::time::Duration::from_secs(1))?;
    for (density, regular, compact, header, row) in [
        (Density::Compact, 32., 26., 28., 34.),
        (Density::Standard, 36., 28., 32., 40.),
        (Density::Comfortable, 40., 32., 36., 48.),
    ] {
        assert_eq!(Density::from_id(density.id()), Some(density));
        let density_id = format!("id:density-{}", density.id());
        app.press(&density_id)?;
        for style in VisualStyle::ALL {
            let style_id = format!("id:style-{}", style.id());
            app.press(&style_id)?;
            for id in [&*style_id, &*density_id, "id:custom"] {
                assert!(app.screen().selected(id)?, "{id}");
            }
            assert!(!app.screen().matches("id:edit-3")?);
            for (id, height) in [
                ("id:columns", header),
                ("id:row-0", row),
                ("id:edit-1", compact),
            ] {
                let layout = app.screen().layout(id)?.unwrap();
                assert_eq!(
                    layout.bounds.size.height,
                    px(height),
                    "{id} {style:?} {density:?}"
                );
            }
            app.press("id:edit-1")?;
            app.wait_for("id:name")?;
            assert_eq!(app.screen().input_text("id:name")?, Some("设计资料"));
            for id in ["id:name", "id:layout", "id:cancel", "id:commit"] {
                let layout = app.screen().layout(id)?.unwrap();
                assert!(!layout.clipped, "{id} {style:?} {density:?}");
                assert_eq!(
                    layout.bounds.size.height,
                    px(regular),
                    "{id} {style:?} {density:?}"
                );
            }
            app.press_key("escape")?;
            app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
        }
    }
    app.press("id:undo")?;
    app.wait_for("id:row-1 >> text:资料查阅")
}

#[component]
fn Timing() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            global::<nsh_ui_components::TextScale>().set(nsh_ui_components::TextScale(1.25));
            timing::page(move || palette, false)
        })
        .into_element()
}

#[test]
fn large_text_aligns_readouts_and_preserves_inherited_values() -> Result<(), String> {
    let mut app = start(Root::of::<Timing>(), 390.);
    app.wait_for("id:animation-ms")?;
    let field = app.screen().layout("id:animation-ms")?.unwrap();
    assert!(!field.clipped);
    for id in ["id:scroll-ms", "id:resize-ms"] {
        let other = app.screen().layout(id)?.unwrap();
        assert_eq!(other.bounds.size.width, field.bounds.size.width);
        assert_eq!(other.bounds.origin.x, field.bounds.origin.x);
        assert!(!other.clipped);
    }
    let thumb = "id:focus-ms >> role:adjustable";
    let pos = |app: &Headless| -> Result<_, String> {
        Ok(app.screen().layout("id:focus-timing")?.unwrap().bounds)
    };
    let initial = pos(&app)?;
    assert!(!app.screen().enabled(thumb)?);
    app.wait_for("id:focus-ms >> text:175")?;
    app.press_key("tab")?;
    app.press_key("right")?;
    app.wait_for("id:animation-ms >> text:180")?;
    app.wait_for("id:focus-ms >> text:180")?;
    app.press("id:focus-timing")?;
    app.wait_for("id:focus-ms >> text:180")?;
    assert_eq!(pos(&app)?, initial);
    assert!(app.screen().enabled(thumb)?);
    app.drag_and_hold(thumb, Point::new(px(60.), px(0.)), Default::default())?;
    assert!(!app.screen().matches("id:focus-ms >> text:180")?);
    app.drop_held()?;
    app.wait_for("id:animation-ms >> text:180")?;
    app.wait_for("id:scroll-ms >> text:240")?;
    app.press("id:focus-timing")?;
    assert!(!app.screen().enabled(thumb)?);
    assert_eq!(pos(&app)?, initial);
    app.wait_for("id:focus-ms >> text:180")?;
    app.wait_for("id:resize-ms >> text:95")
}

#[component]
fn NumericRow() -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            global::<nsh_ui_components::TextScale>().set(nsh_ui_components::TextScale(1.25));
            nsh_ui_components::setting::numeric_row_named(
                move || p,
                "duration",
                "默认时长",
                (0., 1000., 5.),
                " ms",
                || 1000.,
                |_| {},
            )
        })
        .into_element()
}

#[test]
fn numeric_row_stacks_before_it_squeezes_the_label_or_unit() -> Result<(), String> {
    for width in [390., 960.] {
        let mut app = start(Root::of::<NumericRow>(), width);
        app.wait_for("id:duration")?;
        let screen = app.screen();
        let field = screen.layout("id:duration")?.unwrap();
        assert!(!field.clipped);
        let label = screen.layout("text:默认时长")?.unwrap().bounds;
        let number = screen.layout("id:duration >> text:1000")?.unwrap().bounds;
        let unit = screen.layout("id:duration >> text:ms")?.unwrap().bounds;
        assert!(number.origin.x + number.size.width <= unit.origin.x);
        assert!((number.origin.y.0 - unit.origin.y.0).abs() < 4.);
        if width == 390. {
            assert!(label.origin.y + label.size.height <= field.bounds.origin.y);
        } else {
            assert!(label.origin.x + label.size.width <= field.bounds.origin.x);
        }
    }
    Ok(())
}

#[test]
fn workspace_text_distinguishes_labels_readouts_and_instructions() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 760.);
    app.wait_for("id:edit-0")?;
    let screen = app.screen();
    for (selector, size, weight) in [
        ("id:columns >> text:名称", 13., 500),
        ("id:row-0 >> text:开发", 14., 500),
        ("id:row-0 >> text:连续", 14., 400),
        ("id:edit-0 >> text:编辑", 13., 400),
        ("id:custom >> text:3", 12., 400),
    ] {
        let style = screen.span_style(selector)?;
        assert_eq!(style.font_size, px(size), "{selector}");
        assert_eq!(style.font_weight, weight, "{selector}");
    }
    app.press("id:edit-0")?;
    app.wait_for("id:name")?;
    let screen = app.screen();
    for (selector, size, weight) in [
        ("id:editor >> text:编辑工作区 1", 18., 600),
        ("id:editor >> text:名称", 13., 500),
        ("id:editor >> text:留空时显示工作区编号", 13., 400),
        ("id:editor >> text:2 / 24", 12., 400),
    ] {
        let style = screen.span_style(selector)?;
        assert_eq!(style.font_size, px(size), "{selector}");
        assert_eq!(style.font_weight, weight, "{selector}");
    }
    Ok(())
}

#[component]
fn Saving() -> impl IntoElement {
    window_page(page::Scene::Saving)
}

#[test]
fn busy_editor_blocks_changes_and_can_be_dismissed() -> Result<(), String> {
    let mut app = start(Root::of::<Saving>(), 760.);
    app.wait_for("id:commit >> text:写入中…")?;
    for id in ["id:name", "id:layout", "id:commit"] {
        assert!(!app.screen().enabled(id)?, "{id}");
    }
    assert!(app.screen().accessibility_state("id:commit")?.busy);
    assert_eq!(app.screen().input_text("id:name")?, Some("开发环境"));
    app.press("id:cancel")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    app.press("id:edit-0")?;
    app.wait_for("id:name")?;
    assert!(app.screen().enabled("id:name")?);
    assert_eq!(app.screen().input_text("id:name")?, Some("开发"));
    Ok(())
}

#[test]
fn pointer_feedback_keeps_targets_stable_until_release() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 760.);
    app.wait_for("id:edit-0")?;
    app.press("id:edit-0")?;
    app.wait_for("id:name")?;
    app.type_text("id:name", "项目")?;
    let button = "id:commit";
    let bg = |app: &Headless| -> Result<_, String> {
        Ok(app.screen().view_style(button)?.unwrap().background_color)
    };
    let bounds = app.screen().layout(button)?.unwrap().bounds;
    let normal = bg(&app)?;
    app.hover(button)?;
    let hover = bg(&app)?;
    assert_ne!(normal, hover);
    app.drag_and_hold(button, Point::new(px(0.), px(0.)), Default::default())?;
    // The platform paints the active color. The headless tree can verify
    // hit geometry and that the action has not fired while held.
    assert!(app.screen().matches("id:editor")?);
    assert_eq!(bounds, app.screen().layout(button)?.unwrap().bounds);
    app.drop_held()?;
    app.wait_for("id:row-0 >> text:项目")
}

#[test]
fn menu_navigation_does_not_change_the_choice_until_confirmed() -> Result<(), String> {
    let mut app = start(Root::of::<Editor>(), 760.);
    app.wait_for("id:name")?;
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:layout-adaptive")?;
    app.press_key("down")?;
    app.wait_for("id:layout >> text:连续")?;
    app.press_key("enter")?;
    app.wait_for("id:layout >> text:翻页")?;
    app.wait_for("id:editor >> text:按列宽分页显示")?;
    // Move to the submit button, reopen with the pointer, then use keys.
    app.press_key("tab")?;
    app.press_key("tab")?;
    app.press("id:layout")?;
    app.wait_for("id:layout-adaptive")?;
    app.press_key("down")?;
    app.press_key("escape")?;
    app.wait_for("id:layout >> text:翻页")?;
    app.press_key("enter")?;
    app.wait_for("id:layout-adaptive")
}

#[component]
fn PausedTiming() -> impl IntoElement {
    let palette = default_palette();
    nsh_core::element::desktop::window()
        .id("paused")
        .content(move || timing::page(move || palette, true))
        .into_element()
}

#[test]
fn disabled_timing_retains_switch_states_and_readouts() -> Result<(), String> {
    let mut app = start(Root::of::<PausedTiming>(), 760.);
    app.wait_for("id:scroll-timing")?;
    for (id, state) in [
        ("id:scroll-timing", nsh_core::Checked::True),
        ("id:focus-timing", nsh_core::Checked::False),
    ] {
        let a = app.screen().accessibility_state(id)?;
        assert!(a.disabled);
        assert_eq!(a.checked, Some(state));
    }
    for id in [
        "id:animation-ms",
        "id:scroll-ms",
        "id:focus-ms",
        "id:resize-ms",
    ] {
        assert!(!app.screen().enabled(&format!("{id} >> role:adjustable"))?);
    }
    app.press_key("tab")?;
    app.press_key("right")?;
    app.wait_for("id:animation-ms >> text:175")?;
    app.wait_for("id:scroll-ms >> text:240")
}

#[component]
fn Retry() -> impl IntoElement {
    window_page(page::Scene::Retry)
}

#[test]
fn failure_keeps_the_draft_and_retry_commits_a_new_baseline() -> Result<(), String> {
    let mut app = start(Root::of::<Retry>(), 760.);
    app.wait_for("id:save")?;
    app.press("id:custom")?;
    let action = |app: &Headless| -> Result<_, String> {
        Ok(app.screen().layout("id:save")?.unwrap().bounds)
    };
    let target = action(&app)?;
    app.press("id:save")?;
    app.wait_for("id:save >> text:保存中…")?;
    assert!(app.screen().accessibility_state("id:save")?.busy);
    for id in ["id:reset", "id:save", "id:undo", "id:edit-0"] {
        assert!(!app.screen().enabled(id)?, "{id}");
    }
    app.press_key("enter")?;
    app.wait_for("保存超时，草稿已保留")?;
    app.wait_for("id:save >> text:重试保存")?;
    assert!(app.screen().enabled("id:undo")?);
    assert_eq!(action(&app)?, target);
    app.wait_for("id:row-1 >> text:设计资料")?;
    assert!(app.screen().selected("id:custom")?);
    app.press_key("enter")?;
    app.wait_for("工作区设置已保存")?;
    assert!(!app.screen().enabled("id:save")?);
    assert!(!app.screen().matches("id:undo")?);
    assert!(!app.screen().matches("id:row-1 >> text:未保存")?);
    app.press("id:reset")?;
    app.wait_for("id:confirm")?;
    app.press("id:confirm")?;
    app.wait_for("id:show-all")?;
    app.press_key("enter")?;
    app.wait_for("id:row-1 >> text:设计资料")?;
    assert!(!app.screen().enabled("id:save")?);
    Ok(())
}

#[test]
fn reset_is_safe_by_default_and_undo_restores_the_previous_draft() -> Result<(), String> {
    let mut app = start(Root::of::<Changed>(), 390.);
    app.wait_for("id:reset")?;
    app.press("id:custom")?;
    app.press("id:reset")?;
    app.wait_for("id:reset-dialog")?;
    let modal = app
        .screen()
        .accessibility(Some("id:reset-dialog"))?
        .unwrap();
    assert_eq!(modal.role, Some(AccessibilityRole::AlertDialog));
    for id in ["cancel", "confirm"] {
        let action = format!("id:reset-dialog >> id:{id}");
        assert_eq!(
            app.screen().accessibility(Some(&action))?.unwrap().role,
            Some(AccessibilityRole::Button)
        );
    }
    for key in ["enter", "escape"] {
        app.press_key(key)?;
        app.wait_for_gone("id:reset-dialog", std::time::Duration::from_secs(1))?;
        app.wait_for("id:row-1 >> text:设计资料")?;
        app.press_key("enter")?;
        app.wait_for("id:reset-dialog >> text:重置 3 个工作区？")?;
    }
    app.press_key("tab")?;
    app.press_key("enter")?;
    app.wait_for("id:show-all")?;
    assert!(!app.screen().enabled("id:reset")?);
    assert!(app.screen().selected("id:custom")?);
    app.press("id:undo")?;
    for name in ["开发", "设计资料", "沟通"] {
        app.wait_for(&format!("id:workspaces >> text:{name}"))?;
    }
    app.press("id:undo")?;
    app.wait_for("id:row-1 >> text:资料查阅")?;
    assert!(!app.screen().enabled("id:save")?);
    Ok(())
}

#[test]
fn scrollable_editor_keeps_footer_and_returns_to_scrolled_row() -> Result<(), String> {
    let mut app = start(Root::of::<Workspaces>(), 760.);
    app.set_viewport(Size::new(px(760.), px(260.)))?;
    app.wait_for("id:rows")?;
    app.scroll("id:rows", px(400.))?;
    let bounds =
        |app: &Headless, id| -> Result<_, String> { Ok(app.screen().layout(id)?.unwrap().bounds) };
    let row = bounds(&app, "id:edit-8")?;
    app.press("id:edit-8")?;
    app.wait_for("id:dialog-body")?;
    let footer = bounds(&app, "id:commit")?;
    let field = bounds(&app, "id:layout")?;
    app.scroll("id:dialog-body", px(120.))?;
    assert!(bounds(&app, "id:layout")?.origin.y < field.origin.y);
    assert_eq!(footer, bounds(&app, "id:commit")?);
    app.press("id:layout")?;
    app.wait_for("id:layout-adaptive")?;
    app.press_key("end")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:layout-adaptive", std::time::Duration::from_secs(1))?;
    app.press_key("escape")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    assert_eq!(row, bounds(&app, "id:edit-8")?);
    app.press_key("enter")?;
    app.wait_for("id:editor >> text:编辑工作区 9")
}

#[test]
fn failed_save_does_not_steal_focus_or_block_undo() -> Result<(), String> {
    let mut app = start(Root::of::<Retry>(), 760.);
    app.wait_for("id:save")?;
    app.press("id:save")?;
    app.wait_for("id:save >> text:保存中…")?;
    app.press_key("tab")?;
    app.press_key("end")?;
    app.wait_for_gone("id:edit-3", std::time::Duration::from_secs(1))?;
    assert!(app.screen().selected("id:custom")?);
    app.wait_for("id:save >> text:重试保存")?;
    app.press_key("home")?;
    app.wait_for("id:edit-3")?;
    assert!(app.screen().selected("id:all")?);
    app.press("id:undo")?;
    app.wait_for("id:row-1 >> text:资料查阅")?;
    app.wait_for("id:save >> text:保存设置")?;
    assert!(!app.screen().enabled("id:save")?);
    Ok(())
}

#[component]
fn Shell() -> impl IntoElement {
    let p = default_palette();
    nsh_core::element::desktop::window()
        .id("main")
        .content(move || {
            shell::page(
                move || p,
                page::Scene::Changed,
                shell::Page::Workspaces,
                false,
            )
        })
        .into_element()
}

#[test]
fn window_history_keeps_page_edits_and_selection() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:nav.rules")?;
    assert!(!app.screen().enabled("id:nav.back")?);
    app.press("id:nav.rules")?;
    app.wait_for("id:query")?;
    app.type_text("id:query", "dev")?;
    app.press("id:select-4")?;
    app.press("id:nav.timing")?;
    app.press("id:focus-timing")?;
    app.press("id:nav.back")?;
    assert_eq!(app.screen().input_text("id:query")?, Some("dev"));
    assert_eq!(
        app.screen().accessibility_state("id:select-4")?.checked,
        Some(nsh_core::Checked::True)
    );
    app.press_key("alt+left")?;
    assert!(!app.screen().enabled("id:nav.back")?);
    app.wait_for("id:row-1 >> text:设计资料")?;
    app.press_key("alt+right")?;
    app.press("id:nav.forward")?;
    assert_eq!(
        app.screen().accessibility_state("id:focus-timing")?.checked,
        Some(nsh_core::Checked::True)
    );
    app.press("id:nav.back")?;
    app.press("id:nav.rules")?;
    assert!(app.screen().enabled("id:nav.forward")?);
    app.press("id:nav.workspaces")?;
    assert!(!app.screen().enabled("id:nav.forward")?);
    Ok(())
}

fn pane_width(app: &Headless) -> Result<f32, String> {
    Ok(app
        .screen()
        .layout("id:nav.content")?
        .unwrap()
        .bounds
        .size
        .width
        .0)
}

#[test]
fn divider_and_window_resize_use_the_available_content_width() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 880.);
    app.wait_for("id:nav.rules")?;
    app.press("id:nav.rules")?;
    app.wait_for("id:rule-columns >> text:分类")?;
    let wide = pane_width(&app)?;
    let handle = "id:nav.split >> role:adjustable";
    app.drag_and_hold(handle, Point::new(px(65.), px(0.)), Default::default())?;
    app.drop_held()?;
    let split = pane_width(&app)?;
    assert!(split < 640. && wide > 640., "{split} {wide}");
    assert!(!app.screen().matches("id:rule-columns >> text:分类")?);
    app.press("id:nav.toggle")?;
    assert_eq!(pane_width(&app)?, 880.);
    app.set_viewport(Size::new(px(390.), px(660.)))?;
    app.wait_for("id:nav.menu")?;
    assert_eq!(pane_width(&app)?, 390.);
    app.press("id:nav.menu")?;
    app.press("id:menu.nav.timing")?;
    app.wait_for("id:focus-timing")?;
    app.set_viewport(Size::new(px(880.), px(660.)))?;
    assert_eq!(pane_width(&app)?, 880.);
    app.press("id:nav.toggle")?;
    assert_eq!(pane_width(&app)?, split);
    app.press("id:nav.back")?;
    assert_eq!(pane_width(&app)?, split);
    Ok(())
}

#[test]
fn scroll_position_survives_switching_pages() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:nav.rules")?;
    app.press("id:nav.rules")?;
    app.wait_for("id:rule-body")?;
    let top = |app: &Headless| -> Result<_, String> {
        Ok(app.screen().layout("id:rule-4")?.unwrap().bounds.origin.y)
    };
    let first = top(&app)?;
    app.scroll("id:rule-body", px(150.))?;
    let offset = top(&app)?;
    assert!(offset < first);
    app.press("id:nav.workspaces")?;
    app.press("id:nav.back")?;
    assert_eq!(top(&app)?, offset);
    Ok(())
}

#[test]
fn dialog_keeps_history_shortcuts_out_of_the_background() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:nav.rules")?;
    app.press("id:nav.rules")?;
    app.press("id:nav.workspaces")?;
    app.press("id:edit-0")?;
    app.wait_for("id:editor")?;
    app.press_key("alt+left")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:editor", std::time::Duration::from_secs(1))?;
    assert!(!app.screen().enabled("id:nav.forward")?);
    app.press_key("alt+left")?;
    assert!(app.screen().enabled("id:nav.forward")?);
    Ok(())
}

#[test]
fn navigation_names_the_target_and_reports_pending_work_only_off_page() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:nav.rules")?;
    app.press("id:nav.rules")?;
    assert!(app.screen().selected("id:nav.rules")?);
    let name = |app: &Headless, id: &str| -> Result<_, String> {
        Ok(app.screen().accessibility(Some(id))?.unwrap().name)
    };
    assert_eq!(name(&app, "id:nav.workspaces")?, "工作区 · 未保存");
    assert_eq!(name(&app, "id:nav.back")?, "后退 · 工作区");
    assert!(app.screen().accessibility(Some("id:undo"))?.is_none());
    app.press("id:nav.back")?;
    assert_eq!(name(&app, "id:nav.forward")?, "前进 · 规则集");
    assert_eq!(name(&app, "id:nav.workspaces")?, "工作区");
    app.press("id:undo")?;
    app.press("id:nav.forward")?;
    assert_eq!(name(&app, "id:nav.workspaces")?, "工作区");
    Ok(())
}

#[test]
fn keyboard_resizes_divider_and_respects_both_limits() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:nav.rules")?;
    let width = pane_width(&app)?;
    // The fixed command is a keyboard stop between the links and the divider.
    for _ in 0..17 {
        app.press_key("tab")?;
        app.press_key("right")?;
        if pane_width(&app)? != width {
            break;
        }
    }
    assert!(pane_width(&app)? < width);
    for _ in 0..15 {
        app.press_key("right")?;
    }
    assert_eq!(
        pane_width(&app)?,
        940. - nsh_ui_components::scale::SIDEBAR_MAX - 1.
    );
    for _ in 0..15 {
        app.press_key("left")?;
    }
    assert_eq!(
        pane_width(&app)?,
        940. - nsh_ui_components::scale::SIDEBAR_MIN - 1.
    );
    Ok(())
}

#[test]
fn title_controls_target_the_host_window_and_keep_navigation() -> Result<(), String> {
    use nsh_core::desktop::WindowMode;
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:window.maximize")?;
    app.press("id:nav.rules")?;
    app.press("id:window.maximize")?;
    assert_eq!(
        app.window_state("main")?.unwrap().mode,
        WindowMode::Maximized
    );
    assert_eq!(
        app.screen()
            .accessibility(Some("id:window.maximize"))?
            .unwrap()
            .name,
        "还原"
    );
    app.press("id:window.maximize")?;
    assert_eq!(app.window_state("main")?.unwrap().mode, WindowMode::Normal);
    assert!(app.screen().selected("id:nav.rules")?);
    app.press("id:window.minimize")?;
    assert!(app.window_state("main")?.unwrap().minimized);
    Ok(())
}

#[test]
fn all_destinations_share_heading_origin_and_pinned_action_edges() -> Result<(), String> {
    use nsh_core::platform::ColorScheme;
    for width in [940., 1460.] {
        let mut app = start(Root::of::<Shell>(), width);
        app.wait_for("id:nav.content")?;
        let bounds = |app: &Headless, id: &str| -> Result<_, String> {
            Ok(app
                .screen()
                .layout(id)?
                .ok_or_else(|| format!("no bounds for {id}"))?
                .bounds)
        };
        let origin = bounds(&app, "id:page.title >> text:工作区")?.origin;
        let save = bounds(&app, "id:save")?;
        for scheme in [ColorScheme::Dark, ColorScheme::Light] {
            app.set_environment("appearance", |e| e.color_scheme = scheme)?;
            for (route, title, action) in [
                ("nav.workspaces", "工作区", Some("save")),
                ("nav.timing", "窗口过渡", None),
                ("nav.subscription", "订阅设置", Some("sub.save")),
                ("nav.rules", "规则集", Some("batch")),
            ] {
                app.press(&format!("id:{route}"))?;
                let selector = format!("id:page.title >> text:{title}");
                let pos = bounds(&app, &selector)?.origin;
                assert_eq!(pos, origin, "{route} {width} {scheme:?}");
                let font = app.screen().span_style(&selector)?;
                assert_eq!((font.font_size, font.font_weight), (px(22.), 600));
                if let Some(action) = action {
                    let button = bounds(&app, &format!("id:{action}"))?;
                    assert_eq!(button.origin.y, save.origin.y, "{action}");
                    assert_eq!(
                        button.origin.x + button.size.width,
                        save.origin.x + save.size.width
                    );
                }
                if route == "nav.subscription" {
                    let name = bounds(&app, "id:sub.name")?;
                    assert_eq!(
                        name.origin.x + name.size.width,
                        origin.x + px(nsh_ui_components::scale::FORM)
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn sidebar_and_menu_commands_leave_history_and_the_current_draft_alone() -> Result<(), String> {
    let mut app = start(Root::of::<Shell>(), 940.);
    app.wait_for("id:global.shortcuts")?;
    app.press("id:nav.rules")?;
    app.type_text("id:query", "dev")?;
    app.press("id:nav.timing")?;
    app.press("id:nav.back")?;
    for (width, command) in [
        (940., "id:global.shortcuts"),
        (390., "id:menu.global.shortcuts"),
    ] {
        app.set_viewport(Size::new(px(width), px(680.)))?;
        if width < 640. {
            app.press("id:nav.menu")?;
        }
        app.press(command)?;
        app.wait_for("id:shortcuts.close")?;
        app.press_key("escape")?;
        app.wait_for_gone("id:shortcuts", std::time::Duration::from_secs(1))?;
        assert_eq!(app.screen().input_text("id:query")?, Some("dev"));
        assert!(app.screen().enabled("id:nav.forward")?);
    }
    app.press("id:nav.forward")?;
    app.wait_for("id:focus-timing")
}

#[test]
fn detail_navigation_handles_forward_branches_and_removals() {
    use nsh_ui_components::nav::History;
    let mut h = History::with_details("home");
    h.visit("library");
    h.visit_detail(1, "编辑");
    h.visit_detail(1, "编辑");
    assert_eq!(h.current(), "library");
    h.back();
    assert_eq!(h.detail(), None);
    h.forward();
    assert_eq!(h.detail(), Some(1));
    h.visit("home");
    h.back();
    assert_eq!(h.detail(), Some(1));
    h.back();
    h.visit_detail(2, "编辑");
    h.forward();
    assert_eq!(h.detail(), Some(2));
    h.retain_details(|_, _| false);
    assert_eq!(h.detail(), None);
    h.back();
    assert_eq!(h.current(), "home");
    h.forward();
    h.visit_detail(3, "编辑");
    h.back();
    h.retain_details(|page, id| page != "library" || id != 3);
    h.forward();
    assert_eq!(h.detail(), None);
}
