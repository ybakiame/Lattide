//! Data bindings shared by the native bar, panel and simulated previews.
pub(crate) mod builtin;
pub mod tsx;
pub use builtin::{builtin_sample, volume_step};
use lattide_config::{CustomWidget, NodeKind, WidgetAction, WidgetNode, WidgetValue, WidgetValues};
use lattide_control::Command;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Click,
    Right,
    Middle,
    ScrollUp,
    ScrollDown,
    Button(u16),
}
impl Gesture {
    pub fn name(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Right => "right",
            Self::Middle => "middle",
            Self::ScrollUp => "scroll_up",
            Self::ScrollDown => "scroll_down",
            Self::Button(_) => "button",
        }
    }
    pub fn binding(self, item: &CustomWidget) -> Option<WidgetAction> {
        match self {
            Self::Click => Some(item.on_click),
            Self::Right => Some(item.on_right),
            Self::Middle => Some(item.on_middle),
            Self::ScrollUp => Some(item.on_scroll_up),
            Self::ScrollDown => Some(item.on_scroll_down),
            Self::Button(n) => button(&item.panel, &mut n.checked_sub(1)?),
        }
    }
}

fn button(nodes: &[WidgetNode], skip: &mut u16) -> Option<WidgetAction> {
    for node in nodes {
        if node.kind == NodeKind::Button {
            if *skip == 0 {
                return Some(node.action);
            }
            *skip -= 1;
        }
        if let Some(action) = button(&node.children, skip) {
            return Some(action);
        }
    }
    None
}

pub fn command(action: WidgetAction, current: usize, count: usize) -> Option<Command> {
    use WidgetAction::*;
    let count = count.clamp(1, 9);
    Some(match action {
        Launcher => Command::Launcher,
        Center => Command::Center,
        Settings => Command::Settings,
        Overview => Command::Overview,
        Shortcuts => Command::Shortcuts,
        ToggleEffects => Command::ToggleEffects,
        Width => Command::Width,
        Workspace(n @ 1..=9) => Command::Workspace(n - 1),
        NextWorkspace => Command::Workspace(((current + 1) % count) as u8),
        PreviousWorkspace => Command::Workspace(((current + count - 1) % count) as u8),
        _ => return Option::None,
    })
}

#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    #[serde(skip_serializing_if = "WidgetValues::is_empty")]
    pub settings: WidgetValues,
    pub name: String,
    pub value: String,
    pub detail: String,
    pub percent: Option<u8>,
    pub status: String,
    pub script: String,
    pub state: bool,
    pub workspace: usize,
    pub windows: usize,
    pub clock: String,
    pub time: String,
    pub date: String,
    pub cpu: String,
    pub memory: String,
    pub title: String,
    pub volume: String,
    pub build: String,
    pub media: String,
    pub event: String,
    pub button: u16,
}
impl Data {
    pub fn sample_for(item: &CustomWidget) -> Self {
        Self {
            settings: item.resolved_settings(),
            ..Self::sample(&item.name)
        }
    }
    pub fn sample(name: &str) -> Self {
        Self {
            name: name.into(),
            value: "运行中".into(),
            detail: "最近一次同步成功".into(),
            percent: Some(68),
            status: "running".into(),
            script: "42".into(),
            workspace: 1,
            windows: 3,
            clock: "09:41".into(),
            time: "09:41:28".into(),
            date: "2026-12-26".into(),
            cpu: "CPU 24%".into(),
            memory: "内存 68%".into(),
            title: "编辑器".into(),
            volume: "音量 35%".into(),
            build: "success".into(),
            media: "午后电台".into(),
            ..Default::default()
        }
    }
    /// Substitute only the original template. Values cannot add bindings.
    pub fn format(&self, template: &str) -> String {
        let mut out = String::new();
        let mut rest = template;
        while let Some((head, tail)) = rest.split_once('{') {
            let Some((key, remaining)) = tail.split_once('}') else {
                break;
            };
            out.push_str(head);
            match key {
                "name" => out.push_str(&self.name),
                "value" => out.push_str(&self.value),
                "detail" => out.push_str(&self.detail),
                "percent" => {
                    out.push_str(&self.percent.map_or_else(|| "—".into(), |p| p.to_string()))
                }
                "status" => out.push_str(&self.status),
                "script" => out.push_str(&self.script),
                "state" => out.push_str(if self.state { "on" } else { "off" }),
                "workspace" => out.push_str(&self.workspace.to_string()),
                "windows" => out.push_str(&self.windows.to_string()),
                "clock" => out.push_str(&self.clock),
                "time" => out.push_str(&self.time),
                "date" => out.push_str(&self.date),
                "cpu" => out.push_str(&self.cpu),
                "memory" => out.push_str(&self.memory),
                "title" => out.push_str(&self.title),
                "volume" => out.push_str(&self.volume),
                "build" => out.push_str(&self.build),
                "media" => out.push_str(&self.media),
                _ if let Some(value) = key
                    .strip_prefix("settings.")
                    .and_then(|k| self.settings.get(k)) =>
                {
                    match value {
                        WidgetValue::Text(s) => out.push_str(s),
                        WidgetValue::Bool(v) => out.push_str(if *v { "true" } else { "false" }),
                        WidgetValue::Number(n) => out.push_str(&n.to_string()),
                    }
                }
                _ => {
                    out.push('{');
                    out.push_str(key);
                    out.push('}');
                }
            }
            rest = remaining;
            if out.len() >= 4096 {
                break;
            }
        }
        out.push_str(rest);
        out.chars().take(1024).collect()
    }
}

pub fn uses(nodes: &[WidgetNode], token: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.text.contains(token) || uses(&n.children, token))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelData {
    pub data: Data,
    pub nodes: Option<Vec<WidgetNode>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn external_text_cannot_interpolate_other_fields() {
        let data = Data {
            settings: [("caption".into(), WidgetValue::Text("{title}".into()))].into(),
            value: "{title}".into(),
            ..Data::sample("test")
        };
        assert_eq!(
            data.format("{settings.caption} {settings.unknown}"),
            "{title} {settings.unknown}"
        );
        assert_eq!(
            data.format("{name}: {value} {percent}% {workspace} {typo}"),
            "test: {title} 68% 1 {typo}"
        );
        assert_eq!(
            command(WidgetAction::PreviousWorkspace, 0, 3),
            Some(Command::Workspace(2))
        );
        assert_eq!(
            command(WidgetAction::NextWorkspace, 2, 3),
            Some(Command::Workspace(0))
        );
    }
}
