#![forbid(unsafe_code)]
pub mod animation;
pub mod backdrop;
pub mod border;
pub mod capability;
pub mod dim;
pub mod opacity;
pub mod recovery;

use serde::{Deserialize, Serialize};
pub use {
    animation::{Frame, Transition},
    backdrop::Backdrop,
    capability::Capabilities,
};

#[derive(Debug, Copy, Clone, Default, PartialEq, Eq)]
pub enum CaptionCompat {
    /// Always use custom rounded corners.
    Off,
    /// Use system rounded corners only for extended-caption apps (WinUI / XAML Islands / UWP).
    #[default]
    Auto,
    /// Always use system rounded corners for this window.
    Force,
}
impl CaptionCompat {
    pub fn is_enabled(self) -> bool {
        self != Self::Off
    }
    pub fn is_forced(self) -> bool {
        self == Self::Force
    }
}
impl Serialize for CaptionCompat {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(self.is_enabled())
    }
}
impl<'de> Deserialize<'de> for CaptionCompat {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(if bool::deserialize(deserializer)? {
            Self::Auto
        } else {
            Self::Off
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Effects {
    pub enabled: bool,
    pub active_backdrop: Option<Backdrop>,
    pub inactive_backdrop: Option<Backdrop>,
    pub active: u8,
    pub inactive: u8,
    pub dim: u8,
    pub corner_radius: u8,
    pub caption_compat: CaptionCompat,
    pub backdrop: Backdrop,
    pub active_border: String,
    pub inactive_border: String,
    pub animation_ms: u16,
}
impl Default for Effects {
    fn default() -> Self {
        Self {
            enabled: true,
            active_backdrop: None,
            inactive_backdrop: None,
            active: 96,
            inactive: 86,
            dim: 14,
            corner_radius: 8,
            caption_compat: CaptionCompat::Auto,
            backdrop: Backdrop::Acrylic,
            active_border: "#76DACC".into(),
            inactive_border: "#414855".into(),
            animation_ms: 175,
        }
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Plan {
    pub frame: Frame,
    pub border: Option<u32>,
    pub backdrop: Backdrop,
    pub ms: u16,
    pub radius: u8,
    pub caption_compat: CaptionCompat,
}
impl Effects {
    pub fn validate(&self) -> Result<(), String> {
        if self.corner_radius > 32 {
            return Err("圆角需为 0–32 px".into());
        }
        if !(20..=100).contains(&self.active)
            || !(20..=100).contains(&self.inactive)
            || self.dim > 80
            || self.animation_ms > 1000
        {
            return Err("不透明度需为 20–100，暗化为 0–80，动画为 0–1000 ms".into());
        }
        for color in [&self.active_border, &self.inactive_border] {
            if border::colorref(color).is_none() {
                return Err(format!("无效的 #RRGGBB 颜色 {color}"));
            }
        }
        Ok(())
    }
    pub fn material(&self, focused: bool) -> Backdrop {
        (if focused {
            self.active_backdrop
        } else {
            self.inactive_backdrop
        })
        .unwrap_or(self.backdrop)
    }
    pub fn plan(&self, rect: [i32; 4], focused: bool, c: Capabilities) -> Plan {
        let c = if self.enabled {
            c
        } else {
            Capabilities::default()
        };
        let alpha = if c.opacity {
            opacity::alpha(if focused { self.active } else { self.inactive })
        } else {
            255
        };
        let veil = if c.dim {
            dim::veil(self.dim, focused)
        } else {
            0
        };
        let border = if c.border {
            border::colorref(if focused {
                &self.active_border
            } else {
                &self.inactive_border
            })
        } else {
            None
        };
        Plan {
            frame: Frame { rect, alpha, veil },
            caption_compat: if self.enabled {
                self.caption_compat
            } else {
                CaptionCompat::Off
            },
            radius: if self.enabled { self.corner_radius } else { 0 },
            border,
            backdrop: self.material(focused).resolve(c.backdrop, alpha),
            ms: if c.motion { self.animation_ms } else { 0 },
        }
    }
}
#[cfg(test)]
mod tests;
