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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT, Theme};
    #[test]
    fn theme_colors_roundtrip_and_respect_border_overrides() {
        let source = DEFAULT
            .replace("# active_border =", "active_border =")
            .replace("# focus_left =", "focus_left =");
        let mut c = Config::parse(&source).unwrap();
        let original = c.clone();
        let a = Appearance {
            preset: Theme::Yunagi,
            colors: ThemeColors {
                accent: Some(Rgb(0x1af486)),
                background: Some(Rgb(0x193743)),
            },
        };
        c.set_appearance(a);
        assert_eq!(c.effects.active_border, "#76DACC");
        assert_eq!(c.effects.inactive_border, "#3E4052");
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
