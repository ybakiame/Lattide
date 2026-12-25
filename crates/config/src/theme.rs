//! Only the visual preset and its color seeds cross the theme file boundary.
use super::{Config, err, parent};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::Path,
};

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
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    preset: super::Theme,
    #[serde(default)]
    colors: ThemeColors,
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
    pub fn read(path: &Path) -> Result<Self, String> {
        const LIMIT: u64 = 16384;
        let f = std::fs::File::open(path).map_err(err)?;
        if !f.metadata().map_err(err)?.is_file() {
            return Err("请选择主题文件".into());
        }
        let mut bytes = vec![];
        f.take(LIMIT + 1).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len() > LIMIT as usize {
            return Err("主题文件超过 16 KiB".into());
        }
        let file: File =
            toml::from_slice(&bytes).map_err(|_| "主题文件格式错误，请检查预设、颜色和字段")?;
        if file.version != 1 {
            return Err("不支持此主题版本".into());
        }
        Ok(Self {
            preset: file.preset,
            colors: file.colors,
        })
    }
    pub fn export(self, path: &Path) -> Result<(), String> {
        let doc = toml::to_string_pretty(&File {
            version: 1,
            preset: self.preset,
            colors: self.colors,
        })
        .map_err(|e| e.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(parent(path)).map_err(err)?;
        file.write_all(doc.as_bytes()).map_err(err)?;
        file.persist_noclobber(path).map_err(|e| {
            if e.error.kind() == std::io::ErrorKind::AlreadyExists {
                "文件已存在，请使用新的文件名".to_string()
            } else {
                err(e.error)
            }
        })?;
        Ok(())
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
    fn portable_theme_is_isolated_and_reversible() {
        let source = DEFAULT
            .replace("# active_border =", "active_border =")
            .replace("# focus_left =", "focus_left =");
        let mut c = Config::parse(&source).unwrap();
        let original = c.clone();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("palette.toml");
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
        c.appearance().export(&path).unwrap();
        assert!(original.appearance().export(&path).is_err());
        assert_eq!(Appearance::read(&path).unwrap(), a);
        let doc = std::fs::read_to_string(path).unwrap();
        assert!(doc.contains("#1AF486"));
        assert!(doc.contains("#193743"));
        assert!(
            !doc.contains("WindowsTerminal")
                && !doc.contains("shortcuts")
                && !doc.contains("effects")
        );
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
    #[test]
    fn reject_invalid_or_non_visual_imports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.toml");
        for doc in [
            "version=2\npreset='minamo'",
            "version=1\npreset='other'",
            "version=1\npreset='minamo'\n[shortcuts]",
            "version=1\npreset='yunagi'\n[colors]\npath='file'",
            "version=1\npreset='yunagi'\n[colors]\naccent='#+12345'",
            &" ".repeat(16385),
            DEFAULT,
        ] {
            std::fs::write(&path, doc).unwrap();
            assert!(Appearance::read(&path).is_err());
        }
    }
}
