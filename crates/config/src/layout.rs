//! Window opening policy is independent of the platform and layout engine.
use super::{Config, Effects, Rule, Style};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Center {
    #[default]
    Never,
    OnOverflow,
    Always,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    #[default]
    Right,
    Left,
    First,
    Last,
    Stack,
    Tab,
}

/// A resolved mode never contains an inheritance marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkspaceLayout {
    Scroll,
    Paged,
    Adaptive,
}

pub(super) fn workspace_layouts<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Option<WorkspaceLayout>>, D::Error> {
    let input = Vec::<String>::deserialize(deserializer)?;
    if input.len() > 9 {
        return Err(serde::de::Error::custom("最多可以为 9 个工作区设置布局"));
    }
    input
        .iter()
        .map(|value| match value.as_str() {
            "inherit" => Ok(None),
            "scroll" => Ok(Some(WorkspaceLayout::Scroll)),
            "paged" => Ok(Some(WorkspaceLayout::Paged)),
            "adaptive" => Ok(Some(WorkspaceLayout::Adaptive)),
            _ => Err(serde::de::Error::custom(format!("未知工作区布局 {value}"))),
        })
        .collect()
}

pub(super) fn default_widths() -> Vec<u8> {
    vec![33, 50, 67, 100]
}

pub const WIDGETS: [&str; 5] = ["media", "center", "clock", "cpu", "memory"];

pub(super) fn default_widgets() -> Vec<String> {
    ["media", "center", "clock"].map(String::from).into()
}

pub(super) fn names<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<[String; 9], D::Error> {
    let mut values = Vec::<String>::deserialize(deserializer)?;
    if values.len() > 9 {
        return Err(serde::de::Error::custom("最多可以为 9 个工作区命名"));
    }
    Ok(std::array::from_fn(|i| {
        values.get_mut(i).map(std::mem::take).unwrap_or_default()
    }))
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedWindow {
    pub floating: bool,
    pub effects: Effects,
    /// Zero-based index in the layout. User-facing TOML uses 1 through 9.
    pub workspace: Option<usize>,
    pub column_width: u8,
    pub placement: Placement,
    pub focus_on_open: Option<bool>,
}

impl Rule {
    fn matches(&self, exe: &str, title: &str, class: &str) -> bool {
        self.exe.eq_ignore_ascii_case(exe)
            && self
                .class
                .as_ref()
                .is_none_or(|c| c.eq_ignore_ascii_case(class))
            && self
                .title
                .as_ref()
                .is_none_or(|part| title.to_lowercase().contains(&part.to_lowercase()))
    }
}

impl Style {
    pub(super) fn validate_layout(&self) -> Result<(), String> {
        if self.workspace.is_some_and(|w| !(1..=9).contains(&w)) {
            return Err("工作区编号需为 1–9".into());
        }
        if self.column_width.is_some_and(|w| !(20..=100).contains(&w)) {
            return Err("规则列宽需为 20–100%".into());
        }
        Ok(())
    }
}

impl Config {
    pub fn resolve_window(&self, exe: &str, title: &str, class: &str) -> ResolvedWindow {
        self.resolve_rules(exe, title, class, &self.rules)
    }

    pub(super) fn resolve_rules(
        &self,
        exe: &str,
        title: &str,
        class: &str,
        rules: &[Rule],
    ) -> ResolvedWindow {
        let mut result = ResolvedWindow {
            effects: self.effects.clone(),
            floating: false,
            workspace: None,
            column_width: self.column_width,
            placement: Placement::Right,
            focus_on_open: None,
        };
        result.effects.caption_compat |= ["explorer.exe", "notepad.exe"]
            .iter()
            .any(|name| exe.eq_ignore_ascii_case(name));
        for style in self.group(exe).map(|g| &g.style).into_iter().chain(
            rules
                .iter()
                .filter(|r| r.matches(exe, title, class))
                .map(|r| &r.style),
        ) {
            style.apply(&mut result.effects);
            result.floating = style.floating.unwrap_or(result.floating);
            if let Some(ws) = style.workspace {
                result.workspace = Some(usize::from(ws.saturating_sub(1)));
            }
            result.column_width = style.column_width.unwrap_or(result.column_width);
            result.placement = style.placement.unwrap_or(result.placement);
            result.focus_on_open = style.focus_on_open.or(result.focus_on_open);
        }
        result
    }

    pub fn workspace_layout(&self, index: usize) -> WorkspaceLayout {
        self.workspace_layouts
            .get(index)
            .copied()
            .flatten()
            .unwrap_or(if self.page_columns {
                WorkspaceLayout::Paged
            } else {
                WorkspaceLayout::Scroll
            })
    }

    pub fn set_workspace_layout(&mut self, index: usize, mode: Option<WorkspaceLayout>) {
        if index >= self.workspace_names.len()
            || self.workspace_layouts.get(index).copied().flatten() == mode
        {
            return;
        }
        if index >= self.workspace_layouts.len() {
            self.workspace_layouts.resize(index + 1, None);
        }
        self.workspace_layouts[index] = mode;
        while self.workspace_layouts.last() == Some(&None) {
            self.workspace_layouts.pop();
        }
    }

    /// Keep workspace IDs stable, showing one spare slot after the last in use.
    pub fn workspace_count(&self, current: usize, counts: &[usize; 9]) -> usize {
        if !self.dynamic_workspaces {
            return 9;
        }
        let occupied = (0..9).rfind(|&i| counts[i] != 0 || !self.workspace_names[i].is_empty());
        current
            .max(occupied.unwrap_or_default())
            .saturating_add(2)
            .min(9)
    }

    pub(super) fn validate_layout(&self) -> Result<(), String> {
        if self.width_presets.is_empty()
            || self
                .width_presets
                .iter()
                .enumerate()
                .any(|(i, w)| !(20..=100).contains(w) || self.width_presets[..i].contains(w))
        {
            return Err("列宽预设至少一档，范围为 20–100%，不能重复".into());
        }
        for (i, widget) in self.widgets.iter().enumerate() {
            if !WIDGETS.contains(&widget.as_str()) || self.widgets[..i].contains(widget) {
                return Err(format!("未知或重复的状态栏组件 {widget}"));
            }
        }
        if [self.scroll_ms, self.focus_ms, self.resize_ms]
            .into_iter()
            .flatten()
            .any(|v| v > 1000)
        {
            return Err("滚动、聚焦和缩放时长需为 0–1000 毫秒".into());
        }
        for name in &self.workspace_names {
            if name.trim() != name
                || name.chars().count() > 24
                || name.chars().any(char::is_control)
            {
                return Err("工作区名称最多 24 个字符，不能含控制字符或首尾空格".into());
            }
        }
        Ok(())
    }

    pub(super) fn edit_layout(
        &self,
        old: &Config,
        d: &mut toml_edit::DocumentMut,
    ) -> Result<(), String> {
        use toml_edit::{Array, value};
        if self.center != old.center {
            let value = toml::Value::try_from(self.center).map_err(|e| e.to_string())?;
            d["center"] = toml_edit::value(value.as_str().ok_or("无效居中方式")?);
        }
        if self.width_presets != old.width_presets {
            d["width_presets"] = value(
                self.width_presets
                    .iter()
                    .copied()
                    .map(i64::from)
                    .collect::<Array>(),
            );
        }
        if self.workspace_layouts != old.workspace_layouts {
            d["workspace_layouts"] = value(
                self.workspace_layouts
                    .iter()
                    .map(|mode| match mode {
                        None => "inherit",
                        Some(WorkspaceLayout::Scroll) => "scroll",
                        Some(WorkspaceLayout::Paged) => "paged",
                        Some(WorkspaceLayout::Adaptive) => "adaptive",
                    })
                    .collect::<Array>(),
            );
        }
        if self.workspace_names != old.workspace_names {
            d["workspace_names"] = value(
                self.workspace_names
                    .iter()
                    .map(String::as_str)
                    .collect::<Array>(),
            );
        }
        if self.widgets != old.widgets {
            d["widgets"] = value(self.widgets.iter().map(String::as_str).collect::<Array>());
        }
        for (k, prev, next) in [
            ("scroll_ms", old.scroll_ms, self.scroll_ms),
            ("resize_ms", old.resize_ms, self.resize_ms),
            ("focus_ms", old.focus_ms, self.focus_ms),
        ] {
            if prev != next {
                if let Some(ms) = next {
                    d[k] = value(i64::from(ms));
                } else {
                    d.remove(k);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SRC: &str = "gap=8\ncolumn_width=50\nbar=true\n# keep this\n";

    #[test]
    fn defaults_sequences_and_optional_timing_roundtrip() {
        let mut c = Config::parse(SRC).unwrap();
        assert_eq!(c.workspace_count(0, &[0; 9]), 9);
        assert_eq!(c.edit(SRC).unwrap(), SRC);
        c.width_presets = vec![67, 33, 50];
        c.widgets = vec!["cpu".into(), "clock".into()];
        c.center = Center::OnOverflow;
        c.center_single = true;
        c.scroll_ms = Some(0);
        c.focus_ms = Some(1000);
        c.resize_ms = Some(220);
        c.dynamic_workspaces = true;
        c.workspace_names[2] = "聊天".into();
        let text = c.edit(SRC).unwrap();
        assert!(text.contains("on-overflow") && text.contains("# keep this"));
        assert_eq!(Config::parse(&text).unwrap(), c);
        c.focus_ms = None;
        assert!(!c.edit(&text).unwrap().contains("focus_ms"));
    }

    #[test]
    fn workspace_layout_inheritance_and_edits() {
        use WorkspaceLayout::*;
        let mut c = Config::parse(SRC).unwrap();
        assert!(c.workspace_layouts.is_empty());
        assert_eq!(c.workspace_layout(0), Scroll);
        c.page_columns = true;
        c.set_workspace_layout(8, Some(Adaptive));
        c.set_workspace_layout(0, Some(Scroll));
        c.set_workspace_layout(1, Some(Paged));
        let text = c.edit(SRC).unwrap();
        assert!(text.contains("inherit"));
        assert_eq!(Config::parse(&text).unwrap(), c);
        assert_eq!(c.workspace_layout(0), Scroll);
        assert_eq!(c.workspace_layout(7), Paged);
        assert_eq!(c.workspace_layout(8), Adaptive);
        c.page_columns = false;
        assert_eq!(c.workspace_layout(1), Paged);
        assert_eq!(c.workspace_layout(7), Scroll);
        c.set_workspace_layout(8, None);
        assert_eq!(c.workspace_layouts.len(), 2);
        c.set_workspace_layout(1, None);
        c.set_workspace_layout(0, None);
        assert!(c.workspace_layouts.is_empty());
        assert_eq!(Config::parse(&c.edit(&text).unwrap()).unwrap(), c);
        for value in [
            "['unknown']",
            "['scroll','scroll','scroll','scroll','scroll','scroll','scroll','scroll','scroll','paged']",
        ] {
            assert!(Config::parse(&format!("{SRC}workspace_layouts={value}")).is_err());
        }
    }

    #[test]
    fn workspace_numbers_stay_stable() {
        let c = Config::parse(&format!(
            "{SRC}workspace_names=['开发','','聊天']\ndynamic_workspaces=true"
        ))
        .unwrap();
        assert_eq!(c.workspace_count(0, &[0; 9]), 4);
        assert_eq!(c.workspace_count(4, &[0; 9]), 6);
        assert_eq!(c.workspace_count(8, &[0; 9]), 9);
        let mut counts = [0; 9];
        counts[6] = 1;
        assert_eq!(c.workspace_count(0, &counts), 8);
    }

    #[test]
    fn layout_matches_ordered_window_identity() {
        let src = format!(
            r#"{SRC}
[[groups]]
name="编辑器"
apps=["code.exe"]
workspace=2
column_width=67
focus_on_open=false
placement="left"
[[rules]]
exe="Code.exe"
class="Editor"
placement="stack"
[[rules]]
exe="code.exe"
class="Editor"
title="readme"
workspace=4
placement="tab"
focus_on_open=true
active=100
"#
        );
        let mut c = Config::parse(&src).unwrap();
        let layout = c.resolve_window("CODE.EXE", "README.md", "editor");
        assert_eq!(
            (
                layout.workspace,
                layout.column_width,
                layout.placement,
                layout.focus_on_open
            ),
            (Some(3), 67, Placement::Tab, Some(true))
        );
        assert_eq!(layout.effects.active, 100);
        assert_eq!(
            c.resolve_window("code.exe", "other", "Editor").placement,
            Placement::Stack
        );
        let base = c.resolve_window("code.exe", "README", "Tool");
        assert_eq!(
            (base.workspace, base.placement, base.focus_on_open),
            (Some(1), Placement::Left, Some(false))
        );
        assert_ne!(c.resolve("code.exe").1.active, 100);
        c.groups[0].style.column_width = Some(40);
        c.rules[1].title = None;
        c.rules[1].style.workspace = None;
        assert_eq!(Config::parse(&c.edit(&src).unwrap()).unwrap(), c);
    }

    #[test]
    fn invalid_settings_are_rejected() {
        for raw in [
            "width_presets=[]",
            "width_presets=[19]",
            "width_presets=[101]",
            "width_presets=[50,50]",
            "widgets=['missing']",
            "widgets=['cpu','cpu']",
            "scroll_ms=1001",
            "resize_ms=1001",
            "focus_ms=1001",
            "workspace_names=['','','','','','','','','','']",
            "workspace_names=[' ']",
            "[[groups]]\nname='test'\napps=[]\nworkspace=0",
            "[[rules]]\nexe='test.exe'\nworkspace=10",
            "[[rules]]\nexe='test.exe'\ncolumn_width=10",
            "[[rules]]\nexe='test.exe'\ntitle=' '",
            "[[rules]]\nexe='test.exe'\nclass=''",
        ] {
            assert!(Config::parse(&format!("{SRC}{raw}")).is_err(), "{raw}");
        }
    }
}
