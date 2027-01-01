//! Custom widget declarations. Sharing transports data, never local permissions.
use super::{BuildSource, Config, Widget, WidgetSetting, WidgetStyle, WidgetValues};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::collections::BTreeSet;

mod layout;
pub use layout::{Align, Justify, WidgetLayout};
mod project;
pub use project::{
    ExtensionProtocol, ExtensionRef, HostReady, MAX_WIDGET_SCRIPT_BYTES, WidgetPermission,
};

pub const MAX_WIDGET_SOURCES: usize = 16;
pub const WIDGET_ICONS: [&str; 32] = [
    "clock",
    "calendar",
    "cpu",
    "memory",
    "volume",
    "music",
    "layers",
    "window",
    "activity",
    "battery",
    "cloud",
    "star",
    "terminal",
    "settings",
    "check",
    "pin",
    "skip-back",
    "play",
    "pause",
    "skip-forward",
    "wifi",
    "bluetooth",
    "speaker",
    "headphones",
    "mic",
    "volume-x",
    "search",
    "chevron-down",
    "chevron-right",
    "refresh-cw",
    "power",
    "ellipsis",
];
pub const MAX_WIDGETS: usize = 32;
const MAX_NODES: usize = 128;
pub const MAX_SHARE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WidgetId([u8; 24]);

impl WidgetId {
    pub fn parse(id: &str) -> Result<Self, &'static str> {
        if id.len() > 24
            || !id.starts_with(|c: char| c.is_ascii_lowercase())
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
        {
            return Err("组件标识应为 1–24 个小写字母、数字、短横线或下划线，以字母开头");
        }
        let mut bytes = [0; 24];
        bytes[..id.len()].copy_from_slice(id.as_bytes());
        Ok(Self(bytes))
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap().trim_end_matches('\0')
    }
}

impl Serialize for WidgetId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for WidgetId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WidgetAction {
    #[default]
    None,
    Popup,
    Sidebar,
    Toggle,
    Launcher,
    Center,
    Overview,
    Settings,
    Shortcuts,
    ToggleEffects,
    Width,
    Workspace(u8),
    NextWorkspace,
    PreviousWorkspace,
}

impl WidgetAction {
    const NAMED: [(Self, &'static str); 13] = [
        (Self::None, "none"),
        (Self::Popup, "popup"),
        (Self::Sidebar, "sidebar"),
        (Self::Toggle, "toggle"),
        (Self::Launcher, "launcher"),
        (Self::Center, "center"),
        (Self::Overview, "overview"),
        (Self::Settings, "settings"),
        (Self::Shortcuts, "shortcuts"),
        (Self::ToggleEffects, "toggle_effects"),
        (Self::Width, "width"),
        (Self::NextWorkspace, "next_workspace"),
        (Self::PreviousWorkspace, "previous_workspace"),
    ];
    pub fn parse(key: &str) -> Result<Self, &'static str> {
        if let Some(suffix) = key.strip_prefix("workspace_")
            && let [n @ b'1'..=b'9'] = suffix.as_bytes()
        {
            return Ok(Self::Workspace(n - b'0'));
        }
        Self::NAMED
            .into_iter()
            .find_map(|(action, name)| (name == key).then_some(action))
            .ok_or("未知组件动作，工作区编号应为 1–9")
    }
    pub fn key(self) -> String {
        match self {
            Self::Workspace(n) => format!("workspace_{n}"),
            _ => Self::NAMED
                .into_iter()
                .find(|(action, _)| *action == self)
                .unwrap()
                .1
                .into(),
        }
    }

    fn validate(self) -> Result<(), &'static str> {
        if matches!(self, Self::Workspace(0 | 10..)) {
            return Err("工作区编号应为 1–9");
        }
        Ok(())
    }
}

impl Serialize for WidgetAction {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.key())
    }
}
impl<'de> Deserialize<'de> for WidgetAction {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?).map_err(D::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    #[default]
    Text,
    Heading,
    Button,
    Divider,
    Progress,
    Cover,
    Image,
    Badge,
    Chart,
    VirtualList,
    StatusDot,
    Select,
    Segmented,
    Menu,
    Disclosure,
    Reveal,
    Popover,
    Tooltip,
    Slider,
    Row,
    Column,
    Grid,
    Wrap,
    Stack,
    Scroll,
    List,
    Icon,
}

/// Read directly from the permission-filtered snapshot while a panel is mounted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetBinding {
    MediaProgress,
    MediaTime,
    MediaVolume,
    MediaVolumeText,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetTone {
    Text,
    Muted,
    Primary,
    Success,
    Warning,
    Danger,
    Cover,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetFill {
    Panel,
    Raised,
    Inset,
    Accent,
    Cover,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChartType {
    Sparkline,
    Line,
    Bars,
    Ring,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetNode {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chart: Option<ChartType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Option<u8>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<crate::services::Domain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<WidgetId>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub filterable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<WidgetTone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<WidgetFill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub layout: WidgetLayout,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "rowKey")]
    pub row_key: Option<WidgetId>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub keyed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<WidgetBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<u32>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        rename = "volumeWheel"
    )]
    pub volume_wheel: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<WidgetId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<u8>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub truncate: bool,
    pub kind: NodeKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub action: WidgetAction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub style: WidgetStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<WidgetNode>,
}

impl WidgetNode {
    fn validate_controls(&self) -> Result<(), &'static str> {
        use NodeKind::*;
        if (self.kind == Reveal) != self.visible.is_some() {
            return Err("Reveal 需要布尔值 visible");
        }
        if (self.kind == Chart) != self.chart.is_some()
            || self.kind != Chart && !self.points.is_empty()
            || self.kind == Chart
                && (self.text.trim().is_empty()
                    || self.points.len() > 60
                    || self.points.iter().flatten().any(|n| *n > 100)
                    || self.chart == Some(ChartType::Ring) && self.points.len() != 1)
        {
            return Err("图表需要 label 和最多 60 个 0–100 的整数或 null，环形图只接受单个读数");
        }
        let choice = matches!(self.kind, Select | Segmented);
        if self.checked.is_some()
            && (self.kind != Button || self.id.is_none() || self.icon.is_some())
        {
            return Err("Switch 需要唯一 id");
        }
        if (self.kind == VirtualList) != self.model.is_some()
            || self.kind == VirtualList
                && (self.text.trim().is_empty() || !matches!(self.layout.height, Some(120..=960)))
        {
            return Err("VirtualList 需要系统服务 model、label 和 120–960 的 height");
        }
        if self.filterable
            && self.kind != VirtualList
            && self.kind != Select
            && !(self.kind == List && self.keyed)
        {
            return Err("筛选只用于 Select 和 keyed 列表");
        }
        if (self.checked.is_some()
            || self.filterable
            || matches!(
                self.kind,
                Select | Segmented | Menu | Disclosure | Popover | Tooltip
            ))
            && self.text.trim().is_empty()
        {
            return Err("交互控件需要可访问的名称");
        }
        if !choice && self.selected.is_some() {
            return Err("只有选择控件可以声明选中项");
        }
        if choice || self.kind == Menu {
            if self.children.iter().any(|c| {
                if c.kind == Menu && self.kind == Menu {
                    return false;
                }
                c.kind != Button
                    || c.id.is_none()
                    || c.checked.is_some()
                    || c.text.trim().is_empty()
                    || c.icon.is_some()
            }) {
                return Err("菜单和选项需要带 id 的文字按钮，菜单内可嵌套子菜单");
            }
            if self.selected.is_some() && !self.children.iter().any(|c| c.id == self.selected) {
                return Err("选中项不在列表中");
            }
        }
        Ok(())
    }
    /// Native panels can mount interactive controls and live bindings.
    pub fn panel_only(nodes: &[Self]) -> bool {
        nodes.iter().any(|n| {
            n.bind.is_some()
                || n.model.is_some()
                || n.chart.is_some_and(|kind| kind != ChartType::Sparkline)
                || n.checked.is_some()
                || n.disabled
                || matches!(
                    n.kind,
                    NodeKind::Select
                        | NodeKind::Segmented
                        | NodeKind::Menu
                        | NodeKind::Reveal
                        | NodeKind::Disclosure
                        | NodeKind::Popover
                        | NodeKind::Tooltip
                )
                || n.tone.is_some()
                || n.fill.is_some()
                || matches!(
                    n.kind,
                    NodeKind::Image | NodeKind::Badge | NodeKind::StatusDot
                )
                || n.keyed
                || n.layout != WidgetLayout::default()
                || matches!(
                    n.kind,
                    NodeKind::Cover
                        | NodeKind::Slider
                        | NodeKind::Grid
                        | NodeKind::Wrap
                        | NodeKind::Stack
                        | NodeKind::Scroll
                )
                || Self::panel_only(&n.children)
        })
    }

    /// Same depth-first order as native panel dispatch.
    pub fn buttons(nodes: &[Self]) -> Vec<&Self> {
        Self::of_kind(nodes, NodeKind::Button)
    }
    pub fn of_kind(nodes: &[Self], kind: NodeKind) -> Vec<&Self> {
        fn collect<'a>(nodes: &'a [WidgetNode], kind: NodeKind, output: &mut Vec<&'a WidgetNode>) {
            for node in nodes {
                if node.kind == kind {
                    output.push(node);
                }
                collect(&node.children, kind, output);
            }
        }
        let mut out = Vec::new();
        collect(nodes, kind, &mut out);
        out
    }
}

fn default_width() -> u16 {
    100
}
fn default_click() -> WidgetAction {
    WidgetAction::Popup
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomWidget {
    pub id: WidgetId,
    pub name: String,
    pub label: String,
    #[serde(default = "default_width")]
    pub width: u16,
    pub source: Option<BuildSource>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub script: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<ExtensionRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<WidgetSetting>,
    #[serde(default, skip_serializing_if = "WidgetValues::is_empty")]
    pub values: WidgetValues,
    /// Local consent for this instance's script or TSX sources and declared permissions.
    #[serde(default, skip_serializing_if = "is_default")]
    pub script_enabled: bool,
    #[serde(default = "default_click")]
    pub on_click: WidgetAction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_right: WidgetAction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_middle: WidgetAction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_scroll_up: WidgetAction,
    #[serde(default, skip_serializing_if = "is_default")]
    pub on_scroll_down: WidgetAction,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panel: Vec<WidgetNode>,
}

impl CustomWidget {
    pub fn new(id: WidgetId) -> Self {
        Self {
            id,
            name: "新组件".into(),
            label: "{clock}".into(),
            width: default_width(),
            source: None,
            script: String::new(),
            extension: None,
            settings: Vec::new(),
            values: WidgetValues::new(),
            script_enabled: false,
            on_click: default_click(),
            on_right: WidgetAction::Sidebar,
            on_middle: WidgetAction::None,
            on_scroll_up: WidgetAction::None,
            on_scroll_down: WidgetAction::None,
            panel: vec![WidgetNode {
                text: "{date} {time}".into(),
                ..Default::default()
            }],
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 64
            || self.name.contains(char::is_control)
        {
            return Err("组件名称应为 1–64 个可显示字符".into());
        }
        if self.label.chars().count() > 256 || self.label.contains(char::is_control) {
            return Err("组件标签限 256 个可显示字符".into());
        }
        if !(24..=480).contains(&self.width) {
            return Err("组件宽度应为 24–480".into());
        }
        if self.script.len() > MAX_WIDGET_SCRIPT_BYTES {
            return Err("组件脚本不能超过 16 KiB".into());
        }
        if let Some(project) = &self.extension {
            if !self.script.is_empty() {
                return Err("组件不能同时使用 JavaScript 脚本和 TSX 项目".into());
            }
            project.validate()?;
        }
        for action in [
            self.on_click,
            self.on_right,
            self.on_middle,
            self.on_scroll_up,
            self.on_scroll_down,
        ] {
            action.validate()?;
        }
        self.validate_settings()?;
        validate_widget_nodes(&self.panel)?;
        Ok(())
    }
}

/// Apply the same limits to static panels and trees returned by the TSX host.
pub fn validate_widget_nodes(nodes: &[WidgetNode]) -> Result<(), &'static str> {
    let mut remaining = MAX_NODES;
    validate_nodes(
        nodes,
        1,
        &mut remaining,
        false,
        &mut std::collections::BTreeSet::new(),
    )
}

fn validate_nodes(
    nodes: &[WidgetNode],
    depth: usize,
    remaining: &mut usize,
    keyed_parent: bool,
    ids: &mut std::collections::BTreeSet<WidgetId>,
) -> Result<(), &'static str> {
    if depth > 6 || nodes.len() > *remaining {
        return Err("组件面板最多 6 层、128 个节点");
    }
    *remaining -= nodes.len();
    let mut keys = BTreeSet::new();
    for n in nodes {
        if n.row_key.is_some() != keyed_parent || n.row_key.is_some_and(|key| !keys.insert(key)) {
            return Err("keyed 列表的每个直接子节点均需唯一 rowKey，其他位置不能使用");
        }
        n.validate_controls()?;
        if n.keyed && n.kind != NodeKind::List {
            return Err("只有 List 可以指定 keyed");
        }
        if let Some(id) = n.volume_wheel
            && (id == 0
                || !(n.kind == NodeKind::Row
                    || (n.kind == NodeKind::Slider && n.target == Some(id))))
        {
            return Err("volumeWheel 需要顶栏 Row 或同一输出的音量滑块");
        }
        if n.target.is_some()
            && (n.kind != NodeKind::Slider || n.bind.is_some() || n.target == Some(0))
        {
            return Err("target 仅支持绑定有效服务目标的滑块");
        }
        if let Some(bind) = n.bind {
            use WidgetBinding::*;
            if !match bind {
                MediaProgress => matches!(n.kind, NodeKind::Slider | NodeKind::Progress),
                MediaVolume => n.kind == NodeKind::Slider,
                MediaTime | MediaVolumeText => matches!(n.kind, NodeKind::Text | NodeKind::Heading),
            } {
                return Err("绑定字段与控件类型不符");
            }
        }
        if let Some(id) = n.id
            && (!matches!(n.kind, NodeKind::Button | NodeKind::Slider) || !ids.insert(id))
        {
            return Err("按钮与滑块的 id 应在当前视图内唯一");
        }
        if (n.tone.is_some() && n.style.foreground.is_some())
            || (n.fill.is_some() && n.style.background.is_some())
        {
            return Err("语义角色和手动颜色只能选择一种");
        }
        if n.kind == NodeKind::Image {
            if n.text.trim().is_empty()
                || n.src.as_deref().is_none_or(|name| {
                    !name.starts_with("assets/")
                        || name.len() > 180
                        || name.split('/').any(|s| {
                            s.is_empty()
                                || s.starts_with('.')
                                || !s
                                    .bytes()
                                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
                        })
                        || ![".png", ".jpg", ".jpeg"]
                            .iter()
                            .any(|ext| name.ends_with(ext))
                })
            {
                return Err("Image 需要包内 assets/ 图片和替代文本");
            }
        } else if n.src.is_some() {
            return Err("只有 Image 支持 src");
        }
        if matches!(n.kind, NodeKind::StatusDot | NodeKind::Badge) && n.text.trim().is_empty() {
            return Err("状态标记需要文本说明");
        }
        if n.kind == NodeKind::Slider {
            if n.id.is_none()
                || n.text.trim().is_empty()
                || n.text.chars().any(char::is_control)
                || !matches!(n.value, Some(0..=100))
                || n.action != WidgetAction::None
            {
                return Err("滑块需要 id、名称和 0–100 的整数值");
            }
        } else if n.value.is_some() || n.disabled && n.kind != NodeKind::Button {
            return Err("数值用于滑块，禁用状态用于滑块或按钮");
        }
        if n.truncate && !matches!(n.kind, NodeKind::Heading | NodeKind::Text) {
            return Err("只有标题和标签支持单行截断");
        }
        if n.text.chars().count() > 1024 || n.text.chars().any(|c| c.is_control() && c != '\n') {
            return Err("面板文字限 1024 个字符，可换行");
        }
        if n.kind == NodeKind::Icon && !WIDGET_ICONS.contains(&n.text.as_str()) {
            return Err("未知组件图标");
        }
        if let Some(icon) = &n.icon {
            if n.kind != NodeKind::Button || !WIDGET_ICONS.contains(&icon.as_str()) {
                return Err("按钮图标无效");
            }
            if n.text.trim().is_empty() {
                return Err("图标按钮需要提供无障碍名称");
            }
        }
        n.action.validate()?;
        n.style.validate()?;
        n.layout.validate(n.kind)?;
        if !n.children.is_empty() {
            if !matches!(
                n.kind,
                NodeKind::Row
                    | NodeKind::Column
                    | NodeKind::List
                    | NodeKind::Grid
                    | NodeKind::Wrap
                    | NodeKind::Stack
                    | NodeKind::Scroll
                    | NodeKind::Select
                    | NodeKind::Segmented
                    | NodeKind::Menu
                    | NodeKind::Reveal
                    | NodeKind::Disclosure
                    | NodeKind::Popover
                    | NodeKind::Tooltip
            ) {
                return Err("只有容器可以包含子节点");
            }
            validate_nodes(&n.children, depth + 1, remaining, n.keyed, ids)?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SharedWidget {
    version: u8,
    widget: CustomWidget,
    style: Option<WidgetStyle>,
}

fn check_share_size(src: &str) -> Result<(), String> {
    if src.len() > MAX_SHARE_BYTES {
        return Err("组件分享包不能超过 1 MiB".into());
    }
    Ok(())
}

impl Config {
    pub fn custom(&self, id: WidgetId) -> Option<&CustomWidget> {
        self.custom_widgets.iter().find(|w| w.id == id)
    }
    pub fn custom_mut(&mut self, id: WidgetId) -> Option<&mut CustomWidget> {
        self.custom_widgets.iter_mut().find(|w| w.id == id)
    }
    pub fn source_enabled(&self, source: BuildSource) -> bool {
        self.external_enabled && self.widget_sources.contains(&source)
    }
    pub fn set_widget_source(&mut self, source: BuildSource, enabled: bool) -> Result<(), String> {
        if !enabled {
            self.widget_sources.retain(|s| *s != source);
        } else if !self.widget_sources.contains(&source) {
            if self.build_source == Some(source) {
                return Err("该来源已由构建组件占用".into());
            }
            if self.widget_sources.len() >= MAX_WIDGET_SOURCES {
                return Err("最多可授权 16 个组件来源".into());
            }
            self.widget_sources.push(source);
        }
        Ok(())
    }

    pub(super) fn validate_custom(&self) -> Result<(), String> {
        if self.widget_sources.len() > MAX_WIDGET_SOURCES {
            return Err("最多可授权 16 个组件来源".into());
        }
        let mut sources: BTreeSet<_> = self.build_source.into_iter().collect();
        for source in &self.widget_sources {
            if !sources.insert(*source) {
                return Err(format!("来源 {} 已使用", source.name()));
            }
        }
        if self.custom_widgets.len() > MAX_WIDGETS {
            return Err("最多可创建 32 个组件".into());
        }
        if self
            .custom_widgets
            .iter()
            .filter(|w| w.script_enabled)
            .count()
            > 8
        {
            return Err("最多同时启用 8 个组件脚本".into());
        }
        let mut ids = BTreeSet::new();
        for w in &self.custom_widgets {
            if !ids.insert(w.id) {
                return Err(format!("重复的组件标识 {}", w.id.as_str()));
            }
            w.validate()
                .map_err(|e| format!("组件 {} · {e}", w.id.as_str()))?;
        }
        Ok(())
    }

    pub fn add_extension(
        &mut self,
        reference: ExtensionRef,
        name: String,
        settings: Vec<WidgetSetting>,
    ) -> Result<WidgetId, String> {
        let mut item = CustomWidget::new(
            WidgetId::parse(reference.id.rsplit('.').next().unwrap_or_default())
                .unwrap_or(WidgetId::parse("extension")?),
        );
        item.name = name;
        item.extension = Some(reference);
        item.settings = settings;
        item.panel.clear();
        item.width = 154;
        self.insert_custom(item, None)
    }

    pub fn add_custom(&mut self) -> Result<WidgetId, String> {
        self.insert_custom(CustomWidget::new(WidgetId::parse("widget")?), None)
    }

    pub fn duplicate_custom(&mut self, id: WidgetId) -> Result<WidgetId, String> {
        let mut w = self.custom(id).ok_or("未找到组件")?.clone();
        w.name = format!("{} 副本", w.name.chars().take(61).collect::<String>());
        self.insert_custom(w, self.widget_styles.get(&Widget::Custom(id)).cloned())
    }

    pub fn remove_custom(&mut self, id: WidgetId) -> bool {
        let Some(i) = self.custom_widgets.iter().position(|w| w.id == id) else {
            return false;
        };
        self.custom_widgets.remove(i);
        self.place_widget(Widget::Custom(id), None, 0);
        self.widget_styles.remove(&Widget::Custom(id));
        true
    }

    pub fn export_custom(&self, id: WidgetId) -> Result<String, String> {
        let mut widget = self.custom(id).ok_or("未找到组件")?.clone();
        if widget.extension.is_some() {
            return Err("请导出 .lattide 扩展包".into());
        }
        widget.script_enabled = false;
        widget.values.clear();
        widget.validate()?;
        let style = self.widget_styles.get(&Widget::Custom(id)).cloned();
        if let Some(s) = &style {
            s.validate()?;
        }
        let src = toml::to_string(&SharedWidget {
            version: 1,
            widget,
            style,
        })
        .map_err(|e| e.to_string())?;
        check_share_size(&src)?;
        Ok(src)
    }

    pub fn import_custom(&mut self, src: &str) -> Result<WidgetId, String> {
        check_share_size(src)?;
        // Avoid echoing an untrusted document or its script into the settings UI.
        let mut shared: SharedWidget =
            toml::from_str(src).map_err(|_| "组件分享包格式错误，请检查字段和动作")?;
        if shared.version != 1 || shared.widget.extension.is_some() {
            return Err("不支持的组件分享版本".into());
        }
        shared.widget.values.clear();
        self.insert_custom(shared.widget, shared.style)
    }

    fn insert_custom(
        &mut self,
        mut w: CustomWidget,
        style: Option<WidgetStyle>,
    ) -> Result<WidgetId, String> {
        if self.custom_widgets.len() >= MAX_WIDGETS {
            return Err("最多可创建 32 个组件".into());
        }
        w.script_enabled = false;
        w.validate()?;
        if let Some(s) = &style {
            s.validate()?;
        }
        if self.custom(w.id).is_some() {
            let base = w.id.as_str();
            for i in 2..=MAX_WIDGETS + 1 {
                let suffix = format!("_{i}");
                let prefix = &base[..base.len().min(24 - suffix.len())];
                let candidate = WidgetId::parse(&format!("{prefix}{suffix}"))?;
                if self.custom(candidate).is_none() {
                    w.id = candidate;
                    break;
                }
            }
        }
        let id = w.id;
        self.custom_widgets.push(w);
        if let Some(s) = style {
            self.widget_styles.insert(Widget::Custom(id), s);
        }
        self.widgets.push(Widget::Custom(id));
        Ok(id)
    }
}

#[cfg(test)]
mod tests;
