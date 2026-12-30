//! A widget declares its schema and defaults. Only the local instance owns overrides.
use crate::{Config, CustomWidget, WIDGET_ICONS, Widget, builtin_settings};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type WidgetValues = BTreeMap<String, WidgetValue>;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WidgetValue {
    Bool(bool),
    Number(i64),
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingType {
    Color,
    Number,
    Boolean,
    Text,
    Enum,
    Icon,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetSetting {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: SettingType,
    pub default: WidgetValue,
    pub min: Option<i64>,
    pub max: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

fn valid_label(text: &str) -> bool {
    !text.trim().is_empty() && text.chars().count() <= 64 && !text.contains(char::is_control)
}

impl WidgetSetting {
    fn validate(&self) -> Result<(), &'static str> {
        if self.key.len() > 32
            || !self.key.starts_with(|c: char| c.is_ascii_alphabetic())
            || !self
                .key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || matches!(self.key.as_str(), "constructor" | "prototype")
        {
            return Err("参数标识应以英文字母开头，限 32 个字母、数字或下划线，不能使用保留名称");
        }
        if !valid_label(&self.label) {
            return Err("参数名称应为 1–64 个可显示字符");
        }
        if self.kind == SettingType::Number {
            if !matches!((self.min, self.max), (Some(min), Some(max)) if -1_000_000 <= min && min < max && max <= 1_000_000)
            {
                return Err(
                    "数字参数须设定最小值和最大值，范围为 -1000000 至 1000000，最小值须小于最大值",
                );
            }
        } else if self.min.is_some() || self.max.is_some() {
            return Err("仅数字参数可设置最小值和最大值");
        }
        if matches!(self.kind, SettingType::Enum | SettingType::Icon) {
            if !(1..=32).contains(&self.options.len()) {
                return Err("枚举或图标参数须提供 1–32 个选项");
            }
            let mut seen = BTreeSet::new();
            for option in &self.options {
                if !valid_label(option) || !seen.insert(option) {
                    return Err("选项应为 1–64 个可显示字符，且不能重复");
                }
                if self.kind == SettingType::Icon && !WIDGET_ICONS.contains(&option.as_str()) {
                    return Err("未知组件图标");
                }
            }
        } else if !self.options.is_empty() {
            return Err("仅枚举或图标参数可设置选项");
        }
        self.validate_value(&self.default)
    }

    pub fn validate_value(&self, value: &WidgetValue) -> Result<(), &'static str> {
        use SettingType::*;
        match (self.kind, value) {
            (Boolean, WidgetValue::Bool(_)) => Ok(()),
            (Number, WidgetValue::Number(n)) => {
                if self.min.is_some_and(|min| *n < min) || self.max.is_some_and(|max| *n > max) {
                    return Err("数字参数超出范围");
                }
                Ok(())
            }
            (Text, WidgetValue::Text(text)) => {
                if text.chars().count() > 256 || text.contains(char::is_control) {
                    return Err("文字参数限 256 个可显示字符");
                }
                Ok(())
            }
            (Color, WidgetValue::Text(text)) => lattide_visual_effects::border::colorref(text)
                .map(|_| ())
                .ok_or("颜色参数应为 #RRGGBB"),
            (Enum | Icon, WidgetValue::Text(text)) => self
                .options
                .contains(text)
                .then_some(())
                .ok_or("参数值不在选项中"),
            _ => Err("参数类型不匹配"),
        }
    }
}

pub fn validate(settings: &[WidgetSetting], values: &WidgetValues) -> Result<(), &'static str> {
    if settings.len() > 24 {
        return Err("每个组件最多声明 24 个参数");
    }
    let mut seen = BTreeSet::new();
    let mut defaults = 0;
    let mut resolved = 0;
    for setting in settings {
        setting.validate()?;
        if !seen.insert(&setting.key) {
            return Err("组件参数标识重复");
        }
        let value = values.get(&setting.key);
        if let Some(v) = value {
            setting.validate_value(v)?;
        }
        // Text contains no controls. Accounting for quotes and backslashes,
        // 8 KiB of raw settings encodes to less than 17 KiB of compact JSON.
        let size = |v: &WidgetValue| {
            setting.key.len()
                + match v {
                    WidgetValue::Text(text) => text.len(),
                    _ => 8,
                }
        };
        defaults += size(&setting.default);
        resolved += size(value.unwrap_or(&setting.default));
    }
    if !values.keys().all(|key| seen.contains(key)) {
        return Err("存在未声明的组件参数");
    }
    if defaults.max(resolved) > 8192 {
        return Err("组件参数总大小不能超过 8 KiB");
    }
    Ok(())
}

fn resolve(settings: &[WidgetSetting], values: &WidgetValues) -> WidgetValues {
    settings
        .iter()
        .map(|s| {
            (
                s.key.clone(),
                values.get(&s.key).unwrap_or(&s.default).clone(),
            )
        })
        .collect()
}

impl CustomWidget {
    pub fn resolved_settings(&self) -> WidgetValues {
        resolve(&self.settings, &self.values)
    }

    pub(super) fn validate_settings(&self) -> Result<(), String> {
        validate(&self.settings, &self.values).map_err(str::to_owned)
    }
}

impl Config {
    pub fn widget_settings(&self, widget: Widget) -> Vec<WidgetSetting> {
        match widget {
            Widget::Custom(id) => self
                .custom(id)
                .map(|w| w.settings.clone())
                .unwrap_or_default(),
            _ => builtin_settings(widget),
        }
    }

    pub fn setting_values(&self, widget: Widget) -> WidgetValues {
        match widget {
            Widget::Custom(id) => self
                .custom(id)
                .map(CustomWidget::resolved_settings)
                .unwrap_or_default(),
            _ => resolve(
                &builtin_settings(widget),
                self.builtin_settings
                    .get(&widget)
                    .unwrap_or(&WidgetValues::new()),
            ),
        }
    }

    pub fn set_widget_value(
        &mut self,
        widget: Widget,
        key: String,
        value: WidgetValue,
    ) -> Result<(), String> {
        if let Widget::Custom(id) = widget {
            let w = self.custom_mut(id).ok_or("未找到组件")?;
            let mut next = w.values.clone();
            next.insert(key, value);
            validate(&w.settings, &next)?;
            w.values = next;
        } else {
            let mut next = self
                .builtin_settings
                .get(&widget)
                .cloned()
                .unwrap_or_default();
            next.insert(key, value);
            validate(&builtin_settings(widget), &next)?;
            self.builtin_settings.insert(widget, next);
        }
        Ok(())
    }

    pub fn reset_widget_values(&mut self, widget: Widget) {
        if let Widget::Custom(id) = widget {
            if let Some(w) = self.custom_mut(id) {
                w.values.clear();
            }
        } else {
            self.builtin_settings.remove(&widget);
        }
    }

    pub(super) fn validate_builtin_settings(&self) -> Result<(), String> {
        for (&widget, values) in &self.builtin_settings {
            if matches!(widget, Widget::Custom(_)) {
                return Err("自定义组件的参数值应写在实例的 values 中".into());
            }
            validate(&builtin_settings(widget), values)
                .map_err(|e| format!("组件 {} · {e}", widget.key()))?;
        }
        Ok(())
    }

    pub(super) fn edit_builtin_settings(
        &self,
        old: &Self,
        doc: &mut toml_edit::DocumentMut,
    ) -> Result<(), String> {
        use toml_edit::Item;
        let key = "builtin_settings";
        if self.builtin_settings == old.builtin_settings {
            return Ok(());
        }
        if self.builtin_settings.is_empty() {
            doc.remove(key);
            return Ok(());
        }
        if !doc.contains_key(key) {
            doc[key] = Item::Table(Default::default());
        }
        let table = doc[key]
            .as_table_like_mut()
            .ok_or("内置组件参数表格式错误")?;
        for widget in Widget::ALL {
            let before = old.builtin_settings.get(&widget);
            let after = self.builtin_settings.get(&widget);
            if before == after {
                continue;
            }
            let name = widget.key();
            let Some(values) = after else {
                table.remove(&name);
                continue;
            };
            if !table.contains_key(&name) {
                table.insert(&name, Item::Table(Default::default()));
            }
            let section = table
                .get_mut(&name)
                .and_then(Item::as_table_like_mut)
                .ok_or("内置组件参数表格式错误")?;
            crate::edit_fields(
                section,
                &name,
                before.unwrap_or(&WidgetValues::new()),
                values,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
