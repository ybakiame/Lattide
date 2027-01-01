//! Data bindings shared by the native bar, panel and simulated previews.
pub(crate) mod builtin;
mod compile;
pub mod cover;
#[cfg(any(test, windows))]
pub(crate) mod history;
#[cfg(any(windows, test))]
pub mod state;
pub mod tsx;

#[cfg(any(test, windows))]
pub(crate) fn desktop_info(
    layout: &lattide_control::Layout,
    config: &lattide_config::Config,
) -> lattide_config::widget_data::DesktopInfo {
    use lattide_config::widget_data::{DesktopInfo, WindowInfo, WorkspaceInfo};
    let counts = layout.counts();
    let count = config.workspace_count(layout.current, &counts);
    let workspaces = counts
        .iter()
        .take(count)
        .enumerate()
        .map(|(index, &windows)| WorkspaceInfo {
            index: index + 1,
            name: config.workspace_names[index].clone(),
            current: index == layout.current,
            windows,
        })
        .collect();
    let active = layout
        .windows
        .iter()
        .find(|w| w.active)
        .map(|w| WindowInfo {
            column: (w.rows > 0).then_some(w.column + 1),
            row: (w.rows > 0).then_some(w.row + 1),
            rows: w.rows,
            tabbed: w.tabbed,
            expanded: w.expanded,
            floating: w.floating,
            minimized: w.minimized,
        });
    DesktopInfo {
        workspaces,
        active,
        paused: layout.paused,
    }
}

#[test]
fn desktop_snapshot_matches_dynamic_slots_without_native_handles() {
    let mut layout = lattide_control::Layout {
        current: 1,
        paused: true,
        ..Default::default()
    };
    layout.windows.push(lattide_control::Entry {
        workspace: 1,
        id: 1234567,
        instance: 9876543,
        active: true,
        column: 2,
        row: 1,
        rows: 2,
        tabbed: true,
        ..Default::default()
    });
    let mut cfg = lattide_config::Config::parse(lattide_config::DEFAULT).unwrap();
    cfg.dynamic_workspaces = true;
    cfg.workspace_names = Default::default();
    let info = desktop_info(&layout, &cfg);
    assert_eq!(info.workspaces.len(), 3);
    assert!(info.workspaces[1].current && info.paused);
    assert_eq!(info.workspaces[1].windows, 1);
    assert_eq!(info.active.as_ref().unwrap().column, Some(3));
    assert_eq!(info.active.as_ref().unwrap().row, Some(2));
    let json = serde_json::to_string(&info).unwrap();
    assert!(!json.contains("1234567") && !json.contains("9876543"));
    layout.windows[0].rows = 0;
    layout.windows[0].floating = true;
    assert_eq!(desktop_info(&layout, &cfg).active.unwrap().column, None);
}

pub use builtin::{builtin_sample, volume_step};
use lattide_config::{CustomWidget, NodeKind, WidgetAction, WidgetNode};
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

pub use lattide_config::widget_data::Data;

pub fn uses(nodes: &[WidgetNode], token: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.text.contains(token) || uses(&n.children, token))
}

/// Window lifetime is host-owned. Extensions only see popup/sidebar visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelMode {
    Popup,
    Preview,
    Fixed,
    Sidebar,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanelData {
    pub mode: PanelMode,
    pub cover: Option<cover::Cover>,
    #[serde(default)]
    pub reuse_cover: bool,
    pub button_token: usize,
    pub mount_token: usize,
    pub data: Data,
    pub nodes: Option<Vec<WidgetNode>>,
}

impl PanelData {
    /// Only frames actually written to this panel may populate its cache.
    pub fn compact_cover(&mut self, last: &mut Option<cover::Cover>) {
        self.reuse_cover = self.cover.is_some() && self.cover == *last;
        if self.reuse_cover {
            self.cover = None;
        } else {
            last.clone_from(&self.cover);
        }
    }

    pub fn restore_cover(&mut self, last: &mut Option<cover::Cover>) {
        if self.reuse_cover {
            self.cover.clone_from(last);
            self.reuse_cover = false;
        } else {
            last.clone_from(&self.cover);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lattide_config::WidgetValue;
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
