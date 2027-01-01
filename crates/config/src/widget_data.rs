//! Shared desktop and preview inputs, filtered before crossing the host boundary.
use super::{
    CustomWidget, ExtensionRef, WidgetPermission as Permission, WidgetValue, WidgetValues,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaCommand {
    Previous,
    Toggle,
    Next,
    Seek(u8),
    Volume(u8),
}

impl MediaCommand {
    pub fn percent(self) -> Option<u8> {
        match self {
            Self::Seek(n) | Self::Volume(n) => Some(n),
            _ => None,
        }
    }
}

/// A project may name the root of each of its two panel views.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelAnchor {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelSpec {
    pub id: crate::WidgetId,
    pub anchor: PanelAnchor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelNames {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popup: Option<PanelSpec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar: Option<PanelSpec>,
}

impl PanelNames {
    pub fn is_empty(&self) -> bool {
        self.popup.is_none() && self.sidebar.is_none()
    }
    pub fn validate(&self, popup: bool, sidebar: bool) -> Result<(), &'static str> {
        if self.popup.is_some() && !popup || self.sidebar.is_some() && !sidebar {
            return Err("命名面板不能为空");
        }
        if let Some(side) = self.sidebar {
            if self.popup.is_some_and(|p| p.id == side.id) {
                return Err("弹窗和侧栏不能使用同一面板标识");
            }
            if side.anchor == PanelAnchor::Center {
                return Err("侧栏只能对齐到 start 或 end");
            }
        }
        Ok(())
    }
    pub fn action(&self, id: crate::WidgetId) -> Option<crate::WidgetAction> {
        if self.popup.is_some_and(|p| p.id == id) {
            Some(crate::WidgetAction::Popup)
        } else if self.sidebar.is_some_and(|p| p.id == id) {
            Some(crate::WidgetAction::Sidebar)
        } else {
            None
        }
    }
}

/// Explicit event selection by the bar view. Other surfaces use the same instance.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subscriptions {
    pub tick: bool,
    pub media: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub media_info: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
    pub visibility: bool,
    #[serde(default)]
    pub desktop: bool,
    #[serde(default)]
    pub services: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VolumeStatus {
    Ready,
    Inactive,
    Ambiguous,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaStatus {
    Accepted,
    Rejected,
    Stale,
    Unavailable,
    Failed,
    Busy,
    Superseded,
    Timeout,
}

/// Only the instance that submitted this gesture receives its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaResult {
    pub command: MediaCommand,
    pub status: MediaStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub index: usize,
    pub name: String,
    pub windows: usize,
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub column: Option<usize>,
    pub row: Option<usize>,
    pub rows: usize,
    pub tabbed: bool,
    pub expanded: bool,
    pub floating: bool,
    pub minimized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopInfo {
    pub workspaces: Vec<WorkspaceInfo>,
    pub active: Option<WindowInfo>,
    pub paused: bool,
}

/// Native identity stays in the broker. The generation only travels with local requests.
#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSnapshot {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_seek: bool,
    pub volume: Option<u8>,
    pub volume_status: Option<VolumeStatus>,
    pub default_output: Option<bool>,
    pub position_ms: Option<u64>,
    pub duration_ms: Option<u64>,
    #[serde(skip)]
    pub generation: u64,
    /// Stable through transport toggles on the same track and route.
    #[serde(skip)]
    pub control_group: u64,
}

impl PlayerSnapshot {
    pub fn supports(&self, command: MediaCommand) -> bool {
        match command {
            MediaCommand::Previous => self.can_previous,
            MediaCommand::Toggle => self.can_toggle,
            MediaCommand::Next => self.can_next,
            MediaCommand::Seek(n) => {
                self.can_seek && n <= 100 && self.duration_ms.is_some_and(|d| d > 0)
            }
            MediaCommand::Volume(n) => self.volume.is_some() && n <= 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemSample {
    pub time_ms: u64,
    pub cpu: Option<u8>,
    pub memory: Option<u8>,
}

/// Local logical coordinates only. No device identity or desktop origin.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenInfo {
    pub width: u32,
    pub height: u32,
    pub scale_percent: u32,
    pub anchor_start: u32,
    pub anchor_end: u32,
    pub panel_width: u32,
    pub popup_max_height: u32,
    pub sidebar_height: u32,
}
impl Default for ScreenInfo {
    fn default() -> Self {
        Self {
            width: 1440,
            height: 900,
            scale_percent: 100,
            anchor_start: 1200,
            anchor_end: 1320,
            panel_width: 420,
            popup_max_height: 484,
            sidebar_height: 848,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub samples: Vec<SystemSample>,
    pub screen: ScreenInfo,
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
    pub preview: bool,
    pub player: Option<PlayerSnapshot>,
    #[serde(rename = "mediaResult")]
    pub media_result: Option<MediaResult>,
    pub services: Vec<crate::services::Snapshot>,
    #[serde(rename = "serviceResult")]
    pub service_result: Option<crate::services::Receipt>,
    pub desktop: Option<DesktopInfo>,
    pub panel: Option<String>,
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
            preview: true,
            samples: (0..60)
                .map(|n| SystemSample {
                    time_ms: 1700000000000 + n * 1000,
                    cpu: (n != 25).then_some((12 + (n * 13) % 32) as u8),
                    memory: (n != 25).then_some((40 + n / 5) as u8),
                })
                .collect(),
            services: crate::services::sample(),
            value: "运行中".into(),
            detail: "最近一次同步成功".into(),
            percent: Some(68),
            status: "running".into(),
            script: "42".into(),
            workspace: 1,
            desktop: Some(DesktopInfo {
                paused: false,
                workspaces: vec![
                    WorkspaceInfo {
                        index: 1,
                        name: "工作".into(),
                        windows: 3,
                        current: true,
                    },
                    WorkspaceInfo {
                        index: 2,
                        name: String::new(),
                        windows: 0,
                        current: false,
                    },
                ],
                active: Some(WindowInfo {
                    column: Some(1),
                    row: Some(1),
                    rows: 2,
                    tabbed: true,
                    expanded: false,
                    minimized: false,
                    floating: false,
                }),
            }),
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
            player: Some(PlayerSnapshot {
                title: "午后电台".into(),
                artist: "沿海观察站".into(),
                playing: true,
                can_previous: true,
                can_toggle: true,
                can_next: true,
                can_seek: true,
                volume: Some(35),
                volume_status: Some(VolumeStatus::Ready),
                default_output: Some(true),
                position_ms: Some(72_000),
                duration_ms: Some(226_000),
                generation: 0,
                control_group: 0,
            }),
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

pub fn filtered(project: &ExtensionRef, input: &Data) -> Data {
    use Permission::*;
    let mut d = Data {
        screen: input.screen,
        name: input.name.clone(),
        preview: input.preview,
        panel: input.panel.clone(),
        clock: input.clock.clone(),
        date: input.date.clone(),
        time: input.time.clone(),
        state: input.state,
        ..Default::default()
    };
    d.services = input
        .services
        .iter()
        .filter(|s| project.permissions.contains(&s.domain.permission()))
        .map(crate::services::Snapshot::for_script)
        .collect();
    d.service_result = input
        .service_result
        .filter(|r| r.command.allowed(&project.permissions));
    if project.permissions.contains(&Desktop) {
        d.title.clone_from(&input.title);
        d.workspace = input.workspace;
        d.windows = input.windows;
        d.desktop.clone_from(&input.desktop);
    }
    if project.permissions.contains(&System) {
        d.samples = input.samples[input.samples.len().saturating_sub(60)..].to_vec();
        d.cpu.clone_from(&input.cpu);
        d.memory.clone_from(&input.memory);
        d.volume.clone_from(&input.volume);
    }
    if project.permissions.contains(&Media) {
        d.media.clone_from(&input.media);
        d.player.clone_from(&input.player);
        if !project.permissions.contains(&MediaVolume)
            && let Some(t) = &mut d.player
        {
            t.volume = None;
            t.volume_status = None;
            t.default_output = None;
        }
        if project.permissions.contains(&MediaControl) {
            d.media_result = input.media_result.filter(|result| {
                !matches!(result.command, MediaCommand::Volume(_))
                    || project.permissions.contains(&MediaVolume)
            });
        }
    }
    if project.permissions.contains(&Feed) {
        d.value.clone_from(&input.value);
        d.detail.clone_from(&input.detail);
        d.percent = input.percent;
        d.status.clone_from(&input.status);
        d.build.clone_from(&input.build);
    }
    d
}
