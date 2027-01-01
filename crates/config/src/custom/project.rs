use serde::{Deserialize, Serialize};

pub const MAX_WIDGET_SCRIPT_BYTES: usize = 16 * 1024;

/// The public manifest API and the process wire format evolve independently.
/// Match both before sending any state to a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionProtocol {
    pub api: u16,
    pub wire: u16,
}

impl ExtensionProtocol {
    pub const CURRENT: Self = Self { api: 2, wire: 1 };
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostReady {
    pub ready: bool,
    pub protocol: ExtensionProtocol,
}

impl HostReady {
    pub const CURRENT: Self = Self {
        ready: true,
        protocol: ExtensionProtocol::CURRENT,
    };
}

/// A capability requested by a TSX project. Sharing this list grants no access.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetPermission {
    Desktop,
    System,
    Media,
    #[serde(rename = "media_control")]
    MediaControl,
    #[serde(rename = "media_volume")]
    MediaVolume,
    Feed,
    Actions,
    Storage,
    Audio,
    #[serde(rename = "audio_control")]
    AudioControl,
    Network,
    #[serde(rename = "network_control")]
    NetworkControl,
    Bluetooth,
    #[serde(rename = "bluetooth_control")]
    BluetoothControl,
    Power,
}

impl WidgetPermission {
    pub const ALL: [Self; 15] = [
        Self::Desktop,
        Self::System,
        Self::Media,
        Self::MediaControl,
        Self::MediaVolume,
        Self::Feed,
        Self::Actions,
        Self::Storage,
        Self::Audio,
        Self::AudioControl,
        Self::Network,
        Self::NetworkControl,
        Self::Bluetooth,
        Self::BluetoothControl,
        Self::Power,
    ];

    pub fn validate(permissions: &[Self]) -> Result<(), String> {
        for &permission in permissions {
            if let Some(read) = permission.service_read()
                && !permissions.contains(&read)
            {
                return Err(format!("{} 需要同时声明 {}", permission.key(), read.key()));
            }
        }
        for (i, permission) in permissions.iter().enumerate() {
            if permissions[..i].contains(permission) {
                return Err(format!("组件权限 {} 重复声明", permission.key()));
            }
        }
        if permissions.contains(&Self::MediaControl) && !permissions.contains(&Self::Media) {
            return Err("media_control 需要同时声明 media".into());
        }
        if permissions.contains(&Self::MediaVolume) && !permissions.contains(&Self::MediaControl) {
            return Err("media_volume 需要同时声明 media_control".into());
        }
        Ok(())
    }

    pub fn service_read(self) -> Option<Self> {
        match self {
            Self::AudioControl => Some(Self::Audio),
            Self::NetworkControl => Some(Self::Network),
            Self::BluetoothControl => Some(Self::Bluetooth),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::System => "system",
            Self::Media => "media",
            Self::MediaControl => "media_control",
            Self::MediaVolume => "media_volume",
            Self::Feed => "feed",
            Self::Actions => "actions",
            Self::Storage => "storage",
            Self::Audio => "audio",
            Self::AudioControl => "audio_control",
            Self::Network => "network",
            Self::NetworkControl => "network_control",
            Self::Bluetooth => "bluetooth",
            Self::BluetoothControl => "bluetooth_control",
            Self::Power => "power",
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionRef {
    pub id: String,
    pub version: String,
    pub revision: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hover_popup: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<WidgetPermission>,
}

impl ExtensionRef {
    pub(crate) fn validate_identity(id: &str, revision: &str) -> Result<(), String> {
        if id.len() > 80
            || !id.contains('.')
            || !id.split('.').all(|part| {
                part.starts_with(|c: char| c.is_ascii_lowercase())
                    && part
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            })
        {
            return Err("扩展 ID 无效".into());
        }
        if revision.len() != 64
            || !revision
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("扩展内容标识无效".into());
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), String> {
        Self::validate_identity(&self.id, &self.revision)?;
        if self.version.is_empty()
            || self.version.len() > 128
            || self.version.contains(char::is_control)
        {
            return Err("扩展版本无效".into());
        }
        WidgetPermission::validate(&self.permissions)
    }

    pub fn directory(&self, config: &std::path::Path) -> Result<std::path::PathBuf, String> {
        self.validate()?;
        Ok(crate::parent(config)
            .join("extensions")
            .join(&self.id)
            .join(&self.revision))
    }
}
