use serde::{Deserialize, Serialize};

pub const MAX_WIDGET_SCRIPT_BYTES: usize = 16 * 1024;

/// A capability requested by a TSX project. Sharing this list grants no access.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetPermission {
    Desktop,
    System,
    Media,
    Feed,
    Actions,
}

impl WidgetPermission {
    pub const ALL: [Self; 5] = [
        Self::Desktop,
        Self::System,
        Self::Media,
        Self::Feed,
        Self::Actions,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::System => "system",
            Self::Media => "media",
            Self::Feed => "feed",
            Self::Actions => "actions",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidgetProject {
    pub version: String,
    pub api: u8,
    pub bar: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub popup: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sidebar: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<WidgetPermission>,
}

impl Default for WidgetProject {
    fn default() -> Self {
        Self {
            version: "1.0.0".into(),
            api: 1,
            bar: "export default function Widget({data}: WidgetContext){return <Label>{data.clock}</Label>}".into(),
            popup: String::new(),
            sidebar: String::new(),
            permissions: Vec::new(),
        }
    }
}

impl WidgetProject {
    /// Check the manifest and source sizes. Syntax diagnostics belong to the TSX compiler.
    pub fn validate(&self) -> Result<(), String> {
        if self.api != 1 {
            return Err("仅支持组件 API 版本 1".into());
        }
        let mut parts = self.version.split('.');
        let valid = (0..3).all(|_| {
            parts
                .next()
                .is_some_and(|part| part.parse::<u64>().is_ok_and(|n| n.to_string() == part))
        });
        if !valid || parts.next().is_some() {
            return Err("组件版本应为 x.y.z，例如 1.0.0".into());
        }
        if self.bar.trim().is_empty() {
            return Err("顶栏 TSX 源码不能为空".into());
        }
        for (name, source) in [
            ("顶栏", &self.bar),
            ("弹窗", &self.popup),
            ("侧栏", &self.sidebar),
        ] {
            if source.len() > MAX_WIDGET_SCRIPT_BYTES {
                return Err(format!("{name} TSX 源码不能超过 16 KiB"));
            }
        }
        for (i, permission) in self.permissions.iter().enumerate() {
            if self.permissions[..i].contains(permission) {
                return Err(format!("组件权限 {} 重复声明", permission.key()));
            }
        }
        Ok(())
    }
}
