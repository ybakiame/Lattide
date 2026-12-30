use super::*;
use crate::{DEFAULT, Zone};

fn sample(c: &mut Config) -> WidgetId {
    let id = c.add_custom().unwrap();
    let w = c.custom_mut(id).unwrap();
    w.name = "进度".into();
    w.label = "{script} {value}".into();
    w.source = Some(BuildSource::parse("local.ci").unwrap());
    w.script = "state.i = (state.i || 0) + 1;\nreturn {text: String(state.i)};".into();
    w.script_enabled = true;
    w.on_scroll_up = WidgetAction::PreviousWorkspace;
    w.on_scroll_down = WidgetAction::NextWorkspace;
    w.on_middle = WidgetAction::Toggle;
    w.panel = vec![WidgetNode {
        kind: NodeKind::List,
        children: vec![
            WidgetNode {
                kind: NodeKind::Icon,
                text: "clock".into(),
                ..Default::default()
            },
            WidgetNode {
                kind: NodeKind::Button,
                text: "{detail} · 工作区 9".into(),
                action: WidgetAction::Workspace(9),
                style: WidgetStyle {
                    radius: 4,
                    ..Default::default()
                },
                ..Default::default()
            },
        ],
        ..Default::default()
    }];
    c.widget_styles
        .entry(Widget::Custom(id))
        .or_default()
        .foreground = Some("#aabcde".into());
    id
}

#[test]
fn instances_edit_move_copy_hide_remove_and_reparse() {
    let mut c = Config::parse(DEFAULT).unwrap();
    assert!(c.custom_widgets.is_empty() && c.widget_sources.is_empty() && c.external_enabled);
    assert_eq!(c.edit(DEFAULT).unwrap(), DEFAULT.replace("\r\n", "\n"));
    let first = sample(&mut c);
    let second = c.duplicate_custom(first).unwrap();
    assert_ne!(first, second);
    assert_eq!(
        c.widget_styles[&Widget::Custom(first)],
        c.widget_styles[&Widget::Custom(second)]
    );
    assert!(!c.custom(second).unwrap().script_enabled);
    c.place_widget(Widget::Custom(second), Some(Zone::Left), 0);
    let saved = c.edit(DEFAULT).unwrap();
    assert_eq!(Config::parse(&saved).unwrap(), c);
    c.custom_mut(first).unwrap().width = 480;
    c.place_widget(Widget::Custom(first), None, 0);
    let edited = c.edit(&saved).unwrap();
    assert_eq!(Config::parse(&edited).unwrap(), c);
    assert!(c.remove_custom(second));
    assert!(!c.remove_custom(second));
    assert!(c.custom(first).is_some());
    let removed = c.edit(&edited).unwrap();
    assert!(!removed.contains(second.as_str()));
    assert!(c.remove_custom(first));
    let reset = c.edit(&removed).unwrap();
    assert_eq!(
        Config::parse(&reset).unwrap(),
        Config::parse(DEFAULT).unwrap()
    );
}

#[test]
fn share_does_not_transfer_authority_or_overwrite_instances() {
    let mut sender = Config::parse(DEFAULT).unwrap();
    let id = sample(&mut sender);
    let ci = BuildSource::parse("local.ci").unwrap();
    sender.set_widget_source(ci, true).unwrap();
    let text = sender.export_custom(id).unwrap();
    for key in [
        "script_enabled",
        "widget_sources",
        "external_enabled",
        "rules",
        "shortcuts",
    ] {
        assert!(!text.contains(key));
    }
    let mut target = Config::parse(DEFAULT).unwrap();
    let first = target.import_custom(&text).unwrap();
    assert_eq!(first, id);
    assert_eq!(target.widget_styles, sender.widget_styles);
    assert!(sender.custom(id).unwrap().script_enabled);
    let forged = text.replace("[widget]", "[widget]\nscript_enabled = true");
    let second = target.import_custom(&forged).unwrap();
    assert_ne!(first, second);
    assert!(target.widget_sources.is_empty() && !target.source_enabled(ci));
    for widget in &target.custom_widgets {
        assert!(!widget.script_enabled);
        assert_eq!(widget.source, Some(ci));
        assert_eq!(widget.script, sender.custom(id).unwrap().script);
        assert_eq!(widget.panel, sender.custom(id).unwrap().panel);
    }
    let before = target.clone();
    for bad in [
        format!("widget_sources = ['local.ci']\n{text}"),
        format!("external_enabled = true\n{text}"),
        text.replace("version = 1", "version = 2"),
        text.replace("workspace_9", "workspace_10"),
        text.replace("#aabcde", "red"),
        text.replace("clock", "unknown"),
        " ".repeat(MAX_SHARE_BYTES + 1),
    ] {
        assert!(target.import_custom(&bad).is_err());
        assert_eq!(target, before);
    }
}

#[test]
fn source_grants_are_explicit_independent_and_unique() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let ci = BuildSource::parse("local.ci").unwrap();
    assert!(c.set_widget_source(BuildSource::DEFAULT, true).is_err());
    assert!(!c.source_enabled(ci));
    c.set_widget_source(ci, true).unwrap();
    c.set_widget_source(ci, true).unwrap();
    assert!(c.source_enabled(ci));
    assert_eq!(c.widget_sources, [ci]);
    c.external_enabled = false;
    assert!(!c.source_enabled(ci));
    let saved = c.edit(DEFAULT).unwrap();
    assert_eq!(c, Config::parse(&saved).unwrap());
    c.set_widget_source(ci, false).unwrap();
    c.build_source = None;
    c.set_widget_source(BuildSource::DEFAULT, true).unwrap();
    assert_eq!(c, Config::parse(&c.edit(&saved).unwrap()).unwrap());
    for n in 1..MAX_WIDGET_SOURCES {
        c.set_widget_source(BuildSource::parse(&format!("local.a{n}")).unwrap(), true)
            .unwrap();
    }
    assert!(c.set_widget_source(ci, true).is_err());
}

#[test]
fn reject_dangling_references_duplicate_ids_unknown_fields_and_unsafe_actions() {
    let base = "gap=8\nbar=true\ncolumn_width=50\n";
    let w = "id='first',name='First',label='{value}',source='local.ci'";
    let ok = format!("{base}custom_widgets = [{{{w}}}]\nwidgets=['custom.first']");
    let mut cfg = Config::parse(&ok).unwrap();
    cfg.custom_widgets[0].name = "New".into();
    assert_eq!(Config::parse(&cfg.edit(&ok).unwrap()).unwrap(), cfg);
    for invalid in [
        "widgets=['custom.missing']".to_string(),
        "widget_styles.'custom.missing'.gap=2".to_string(),
        "widget_sources=['local.build']".to_string(),
        "widget_sources=['local.ci','local.ci']".to_string(),
        "widget_sources=['off']".to_string(),
        format!("custom_widgets=[{{{w}}},{{{w}}}]"),
        format!("custom_widgets=[{{{w}}}]\nwidgets=['custom.first','custom.first']"),
        format!("custom_widgets=[{{{w}, command='foo'}}]"),
        format!("custom_widgets=[{{{w}, on_click='exec'}}]"),
        format!("custom_widgets=[{{{w}, width=23}}]"),
        format!("custom_widgets=[{{{w}, width=481}}]"),
        format!("custom_widgets=[{{{w}, panel=[{{kind='text',children=[{{kind='divider'}}]}}]}}]"),
    ] {
        assert!(
            Config::parse(&format!("{base}{invalid}")).is_err(),
            "{invalid}"
        );
    }
    for id in [
        "",
        "a.b",
        "x\0",
        "custom.foo",
        "../x",
        "a ",
        "Ａ",
        "A",
        "3rd",
        "abcdefghijklmnopqrstuvwxy",
    ] {
        assert!(WidgetId::parse(id).is_err());
    }
    for key in [
        "workspace_0",
        "workspace_01",
        "workspace_10",
        "shell",
        "launcher ",
    ] {
        assert!(WidgetAction::parse(key).is_err());
    }
}

#[test]
fn limits_apply_to_the_whole_tree_and_all_instances() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = c.add_custom().unwrap();
    let w = c.custom_mut(id).unwrap();
    w.script = "x".repeat(16 * 1024);
    w.panel = vec![WidgetNode {
        kind: NodeKind::Row,
        children: vec![WidgetNode::default(); MAX_NODES - 1],
        ..Default::default()
    }];
    assert!(w.validate().is_ok());
    w.panel.push(WidgetNode::default());
    assert!(w.validate().is_err());
    w.panel = vec![WidgetNode::default()];
    for _ in 1..6 {
        w.panel = vec![WidgetNode {
            kind: NodeKind::Column,
            children: std::mem::take(&mut w.panel),
            ..Default::default()
        }];
    }
    assert!(w.validate().is_ok());
    w.panel[0].style.radius = 19;
    assert!(w.validate().is_err());
    w.panel[0].style.radius = 18;
    w.panel[0].children[0].action = WidgetAction::Workspace(0);
    assert!(w.validate().is_err());
    w.panel[0].children[0].action = WidgetAction::None;
    w.script.push('x');
    assert!(w.validate().is_err());
    w.script.clear();
    w.panel = vec![WidgetNode {
        kind: NodeKind::Column,
        children: std::mem::take(&mut w.panel),
        ..Default::default()
    }];
    assert!(w.validate().is_err());
    w.panel = w.panel.pop().unwrap().children;
    assert_eq!(Config::parse(&c.edit(DEFAULT).unwrap()).unwrap(), c);

    for i in 1..MAX_WIDGETS {
        let id = c.add_custom().unwrap();
        let w = c.custom_mut(id).unwrap();
        w.script = "return {};".into();
        w.script_enabled = i <= 8;
    }
    assert!(c.add_custom().is_err());
    assert!(c.validate_widgets().is_ok());
    c.custom_mut(id).unwrap().script_enabled = true;
    assert!(c.validate_widgets().is_err());
}

#[test]
fn long_ids_and_all_actions_are_stable() {
    for (action, key) in WidgetAction::NAMED {
        assert_eq!(WidgetAction::parse(key).unwrap(), action);
        assert_eq!(action.key(), key);
    }
    for n in 1..=9 {
        let action = WidgetAction::Workspace(n);
        assert_eq!(WidgetAction::parse(&action.key()).unwrap(), action);
    }
    let mut c = Config::parse(DEFAULT).unwrap();
    let id = WidgetId::parse("a_123456789-123456789_12").unwrap();
    c.custom_widgets.push(CustomWidget::new(id));
    for _ in 1..MAX_WIDGETS {
        let new_id = c.duplicate_custom(id).unwrap();
        assert_ne!(id, new_id);
    }
    assert_eq!(Config::parse(&c.edit(DEFAULT).unwrap()).unwrap(), c);
}

#[test]
fn bundled_focus_widget_imports_twice_without_granting_permissions() {
    let mut config = Config::parse(DEFAULT).unwrap();
    let sample = include_str!("../../../../docs/widgets/focus.toml");
    for expected in ["focus", "focus_2"] {
        let id = config.import_custom(sample).unwrap();
        assert_eq!(id.as_str(), expected);
        let w = config.custom(id).unwrap();
        assert!(!w.script_enabled);
        assert_eq!(w.panel.len(), 5);
        assert_eq!(w.on_right, WidgetAction::Sidebar);
    }
    assert!(config.widget_sources.is_empty());
}

fn tsx_sample(c: &mut Config) -> WidgetId {
    let id = sample(c);
    let w = c.custom_mut(id).unwrap();
    w.script.clear();
    w.tsx = Some(WidgetProject {
        version: "0.12.123".into(),
        popup: "export default function Widget(){\n  return <Label>弹窗</Label>\n}".into(),
        sidebar: "export default function Widget(){\r\n  return <Label>{\"侧栏\"}</Label>\r\n}"
            .into(),
        permissions: WidgetPermission::ALL.to_vec(),
        ..Default::default()
    });
    id
}

#[test]
fn bundled_pulse_imports_all_views_and_round_trips_without_authority() {
    let mut config = Config::parse(DEFAULT).unwrap();
    let sample = include_str!("../../../../docs/widgets/pulse.toml");
    let id = config.import_custom(sample).unwrap();
    let w = config.custom(id).unwrap();
    assert_eq!(id.as_str(), "pulse");
    assert!(!w.script_enabled);
    let project = w.tsx.as_ref().unwrap();
    assert!(project.permissions.is_empty());
    assert!(!project.popup.is_empty() && !project.sidebar.is_empty());
    let mut recipient = Config::parse(DEFAULT).unwrap();
    let share = config.export_custom(id).unwrap();
    recipient.import_custom(&share).unwrap();
    assert_eq!(recipient, config);
}

#[test]
fn tsx_shares_declarations_and_style_but_never_grants_consent() {
    let mut sender = Config::parse(DEFAULT).unwrap();
    let id = tsx_sample(&mut sender);
    let source = sender.custom(id).unwrap().source.unwrap();
    sender.set_widget_source(source, true).unwrap();
    let text = sender.export_custom(id).unwrap();
    assert!(text.starts_with("version = 2\n"));
    assert!(text.contains("[widget.tsx]"));
    for permission in WidgetPermission::ALL {
        assert!(text.contains(&format!("\"{}\"", permission.key())));
    }
    assert!(!text.contains("script_enabled"));
    assert!(!text.contains("widget_sources"));
    let original = sender.custom(id).unwrap().clone();
    assert!(original.script_enabled);
    let copy = sender.duplicate_custom(id).unwrap();
    assert!(!sender.custom(copy).unwrap().script_enabled);
    assert_eq!(sender.custom(copy).unwrap().tsx, original.tsx);
    assert_eq!(sender.custom(id).unwrap(), &original);

    let mut target = Config::parse(DEFAULT).unwrap();
    let forged = text.replace("[widget]", "[widget]\nscript_enabled = true");
    let imported = target.import_custom(&forged).unwrap();
    assert_eq!(id, imported);
    assert_eq!(
        target.widget_styles[&Widget::Custom(id)],
        sender.widget_styles[&Widget::Custom(id)]
    );
    assert!(!target.source_enabled(source));
    let mut expected = original;
    expected.script_enabled = false;
    assert_eq!(target.custom(id).unwrap(), &expected);

    let before = target.clone();
    for bad in [
        text.replace("version = 2", "version = 1"),
        text.replace("version = 2", "version = 3"),
        text.replace("[widget]", "[widget]\nscript = 'return {};'"),
        text.replace("[widget.tsx]", "[widget.tsx]\nscript_enabled = true"),
        text.replace(
            "[widget.tsx]",
            "[widget.tsx]\nwidget_sources = ['local.ci']",
        ),
        text.replace("[widget.tsx]", "[widget.tsx]\nexternal_enabled = true"),
        text.replace("\"actions\"", "\"unknown\""),
        text.replace("\"actions\"", "\"desktop\""),
        text.replace("api = 1", "api = 2"),
        text.replace("version = \"0.12.123\"", "version = \"1.01.0\""),
    ] {
        assert_ne!(bad, text);
        assert!(target.import_custom(&bad).is_err());
        assert_eq!(target, before);
    }
}

#[test]
fn tsx_config_edits_preserve_nested_surfaces_and_other_widgets() {
    let mut c = Config::parse(DEFAULT).unwrap();
    let first = tsx_sample(&mut c);
    let middle = sample(&mut c);
    let last = tsx_sample(&mut c);
    c.custom_mut(last)
        .unwrap()
        .tsx
        .as_mut()
        .unwrap()
        .sidebar
        .clear();
    let saved = c.edit(DEFAULT).unwrap();
    assert_eq!(Config::parse(&saved).unwrap(), c);
    assert_eq!(c.edit(&saved).unwrap(), saved);
    let w = c.custom_mut(first).unwrap();
    w.tsx.as_mut().unwrap().permissions.clear();
    w.tsx.as_mut().unwrap().popup.push_str("\n// updated");
    w.script_enabled = false;
    let edited = c.edit(&saved).unwrap();
    assert_eq!(Config::parse(&edited).unwrap(), c);
    c.remove_custom(middle);
    let removed = c.edit(&edited).unwrap();
    assert_eq!(Config::parse(&removed).unwrap(), c);
    c.custom_mut(first).unwrap().tsx = None;
    let simple = c.edit(&removed).unwrap();
    assert_eq!(Config::parse(&simple).unwrap(), c);
    assert_eq!(simple.matches("[custom_widgets.tsx]").count(), 1);
}

#[test]
fn tsx_checks_version_entrypoint_and_per_surface_byte_limits() {
    let mut project = WidgetProject::default();
    project.validate().unwrap();
    for bad in [
        "",
        "1",
        "0.0",
        "1.2.3.4",
        ".0.0",
        "0..0",
        "0.0.",
        "01.1.0",
        "0.+1.0",
        "0.-1.0",
        "0.0.0-rc",
        "0.0.0+build",
        "0.0.1 ",
        "0.0.１",
    ] {
        project.version = bad.into();
        assert!(project.validate().is_err(), "{bad}");
    }
    project.version = "0.0.0".into();
    project.bar = " \n\t".into();
    assert!(project.validate().is_err());
    project.bar = "a".repeat(MAX_WIDGET_SCRIPT_BYTES);
    project.popup = project.bar.clone();
    project.sidebar = project.bar.clone();
    project.validate().unwrap();
    for i in 0..3 {
        let mut too_big = project.clone();
        let field = match i {
            0 => &mut too_big.bar,
            1 => &mut too_big.popup,
            _ => &mut too_big.sidebar,
        };
        field.pop();
        field.push('字');
        assert!(too_big.validate().is_err());
    }
}
