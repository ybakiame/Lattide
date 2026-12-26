use super::*;

#[derive(Clone, Copy)]
pub(super) enum Template {
    Basic,
    Monitor,
    Counter,
}

pub(super) fn create(c: &mut Config, template: Template) -> Result<WidgetId, String> {
    let id = c.add_custom()?;
    let w = c.custom_mut(id).expect("new instance");
    let node = |kind, text: &str| WidgetNode {
        kind,
        text: text.into(),
        ..Default::default()
    };
    use NodeKind::*;
    match template {
        Template::Basic => {}
        Template::Monitor => {
            w.name = "系统监控".into();
            w.label = "{cpu} · {memory}".into();
            w.width = 168;
            w.panel = vec![
                node(Heading, "系统概况"),
                WidgetNode {
                    children: vec![node(Icon, "activity"), node(Text, "{cpu} · {memory}")],
                    ..node(Row, "")
                },
                node(Divider, ""),
                node(Text, "工作区 {workspace} · {windows} 个窗口"),
                WidgetNode {
                    action: WidgetAction::Overview,
                    ..node(Button, "查看全部窗口")
                },
            ];
        }
        Template::Counter => {
            w.name = "计数器".into();
            w.label = "计数 {script}".into();
            w.on_click = WidgetAction::None;
            w.on_right = WidgetAction::Popup;
            w.panel = vec![
                node(Heading, "已记录 {script} 次"),
                node(Text, "在顶栏点击或向上滚动加一，向下滚动减一。"),
            ];
            w.script = r#"state.n ??= 0;
if (event === "click" || event === "scroll_up") state.n++;
if (event === "scroll_down") state.n--;
return { text: String(state.n) };"#
                .into();
        }
    }
    Ok(id)
}
