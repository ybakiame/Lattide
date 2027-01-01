//! The editor, validator and native bar use the same defaults.
use crate::{Config, SettingType, Widget, WidgetSetting, WidgetValue};
use std::{collections::BTreeMap, sync::LazyLock};

fn schema(widget: Widget) -> Vec<WidgetSetting> {
    use Widget::*;
    use WidgetValue::*;
    let field = |key: &str, label: &str, kind, default| WidgetSetting {
        key: key.into(),
        label: label.into(),
        kind,
        default,
        min: None,
        max: None,
        options: Vec::new(),
    };
    let switch = |key, label, v| field(key, label, SettingType::Boolean, Bool(v));
    let number = |key, label, v, min, max| WidgetSetting {
        min: Some(min),
        max: Some(max),
        ..field(key, label, SettingType::Number, Number(v))
    };
    let choice = |key, label, options: &[&str]| WidgetSetting {
        options: options.iter().map(|s| s.to_string()).collect(),
        ..field(key, label, SettingType::Enum, Text(options[0].into()))
    };
    match widget {
        Launcher => vec![field(
            "label",
            "启动器文字（留空显示图标）",
            SettingType::Text,
            Text(String::new()),
        )],
        Center => vec![field(
            "label",
            "入口文字",
            SettingType::Text,
            Text("控制中心".into()),
        )],
        Workspaces => vec![
            switch("showNames", "显示工作区名称", true),
            switch("hideEmpty", "隐藏空工作区", false),
            choice("indicator", "当前工作区标记", &["底色", "下划线"]),
        ],
        Clock => vec![
            choice("format", "时间格式", &["24h", "12h"]),
            switch("showSeconds", "显示秒数", false),
            choice("date", "日期格式", &["隐藏", "月-日", "年-月-日"]),
        ],
        Title => vec![number("maxLength", "标题最大字数", 120, 4, 300)],
        Volume => vec![
            switch("showPercent", "显示百分比", true),
            number("step", "滚轮步长（%）", 5, 1, 20),
        ],
        Media => vec![
            switch("showArtist", "显示歌手", true),
            switch("showControls", "显示播放控制", true),
            number("maxWidth", "最大宽度（px）", 432, 108, 720),
        ],
        Cpu | Memory => vec![switch("showLabel", "显示指标名称", true)],
        Build => vec![switch("hideSuccess", "构建成功时隐藏", false)],
        Custom(_) => vec![],
    }
}

static SCHEMAS: LazyLock<BTreeMap<Widget, Vec<WidgetSetting>>> =
    LazyLock::new(|| Widget::ALL.into_iter().map(|w| (w, schema(w))).collect());

pub fn builtin_settings(widget: Widget) -> Vec<WidgetSetting> {
    SCHEMAS.get(&widget).cloned().unwrap_or_default()
}

impl Config {
    /// Borrow the effective value without rebuilding a settings form on each frame.
    pub fn builtin_value(&self, widget: Widget, key: &str) -> Option<&WidgetValue> {
        self.builtin_settings
            .get(&widget)
            .and_then(|v| v.get(key))
            .or_else(|| {
                SCHEMAS
                    .get(&widget)?
                    .iter()
                    .find(|s| s.key == key)
                    .map(|s| &s.default)
            })
    }
}
