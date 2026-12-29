use super::Config;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(u32);
impl Rgb {
    pub fn from_rgb(rgb: u32) -> Self {
        Self(rgb & 0xffffff)
    }
    pub fn value(self) -> u32 {
        self.0
    }
}
impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        lattide_visual_effects::border::colorref(&s)
            .map(|bgr| Self(bgr.swap_bytes() >> 8))
            .ok_or_else(|| "主题颜色需要 #RRGGBB 格式".into())
    }
}
impl From<Rgb> for String {
    fn from(c: Rgb) -> Self {
        format!("#{:06X}", c.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeColors {
    pub accent: Option<Rgb>,
    pub background: Option<Rgb>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub preset: super::Theme,
    pub colors: ThemeColors,
}

impl Appearance {
    pub fn borders(self) -> [String; 2] {
        let (a, b) = self.preset.border_colors();
        [
            self.colors
                .accent
                .map(String::from)
                .unwrap_or_else(|| a.into()),
            b.into(),
        ]
    }
}

impl Config {
    pub fn appearance(&self) -> Appearance {
        Appearance {
            preset: self.theme,
            colors: self.theme_colors,
        }
    }
    pub fn set_appearance(&mut self, next: Appearance) {
        self.theme = next.preset;
        self.theme_colors = next.colors;
        let [active, inactive] = next.borders();
        if !self.border_overrides[0] {
            self.effects.active_border = active;
        }
        if !self.border_overrides[1] {
            self.effects.inactive_border = inactive;
        }
    }
    pub fn set_theme(&mut self, next: super::Theme) {
        self.set_appearance(Appearance {
            preset: next,
            ..Default::default()
        });
    }
    pub fn border_overrides(&self) -> [bool; 2] {
        self.border_overrides
    }
    pub fn set_border(&mut self, focused: bool, value: Option<String>) {
        let index = usize::from(!focused);
        self.border_overrides[index] = value.is_some();
        let color = value.unwrap_or_else(|| self.appearance().borders()[index].clone());
        if focused {
            self.effects.active_border = color;
        } else {
            self.effects.inactive_border = color;
        }
    }
}

/// Presentation preferences for the NSH desktop surfaces. Keep the configuration crate renderer-free.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Interface {
    pub style: String,
    pub density: String,
    pub text_percent: u8,
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            style: "soft".into(),
            density: "compact".into(),
            text_percent: 100,
        }
    }
}

impl Interface {
    pub(super) fn validate(&self) -> Result<(), String> {
        if !matches!(self.style.as_str(), "soft" | "standard" | "minimal") {
            return Err("界面风格须为 soft、standard 或 minimal".into());
        }
        if !matches!(
            self.density.as_str(),
            "compact" | "standard" | "comfortable"
        ) {
            return Err("界面密度须为 compact、standard 或 comfortable".into());
        }
        if !matches!(self.text_percent, 100 | 110 | 125) {
            return Err("设置文字比例须为 100、110 或 125".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT, Theme};
    #[test]
    fn interface_defaults_and_overrides_roundtrip() {
        let source = "gap=10\ncolumn_width=50\nbar=true\n";
        for src in [DEFAULT, source] {
            let mut c = Config::parse(src).unwrap();
            assert_eq!(c.theme, Theme::SeaSalt);
            assert_eq!(c.interface.style, "soft");
            assert_eq!(c.interface.density, "compact");
            assert_eq!(c.interface.text_percent, 100);
            c.interface.style = "minimal".into();
            c.interface.density = "comfortable".into();
            c.interface.text_percent = 125;
            for theme in [
                Theme::SeaSalt,
                Theme::Ink,
                Theme::Custom,
                Theme::Linen,
                Theme::Graphite,
                Theme::Teal,
            ] {
                c.set_theme(theme);
                assert_eq!(Config::parse(&c.edit(src).unwrap()).unwrap(), c);
            }
        }
        for bad in ["style='unknown'", "density='invalid'", "text_percent=0"] {
            assert!(Config::parse(&format!("{source}[interface]\n{bad}")).is_err());
        }
    }

    #[test]
    fn theme_colors_roundtrip_and_respect_border_overrides() {
        let source = DEFAULT
            .replace("# active_border =", "active_border =")
            .replace("# focus_left =", "focus_left =");
        let mut c = Config::parse(&source).unwrap();
        let original = c.clone();
        let a = Appearance {
            preset: Theme::Graphite,
            colors: ThemeColors {
                accent: Some(Rgb(0x1af486)),
                background: Some(Rgb(0x193743)),
            },
        };
        c.set_appearance(a);
        assert_eq!(c.effects.active_border, "#98B4C8");
        assert_eq!(c.effects.inactive_border, "#494654");
        let text = c.edit(&source).unwrap();
        let mut restored = Config::parse(&text).unwrap();
        assert_eq!(restored, c);
        restored.set_appearance(original.appearance());
        assert_eq!(restored, original);
        restored.set_border(true, None);
        restored.set_appearance(a);
        assert_eq!(restored.effects.active_border, "#1AF486");
        assert_eq!(
            Config::parse(&restored.edit(&text).unwrap()).unwrap(),
            restored
        );
    }
}
