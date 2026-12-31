//! Presentation shared by panels attached to the status bar.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelWidth {
    Compact,
    #[default]
    Standard,
    Wide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PanelSettings {
    pub width: PanelWidth,
    pub gap: u8,
    pub accent_line: bool,
    pub show_header: bool,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            width: PanelWidth::Standard,
            gap: 8,
            accent_line: false,
            show_header: false,
        }
    }
}

impl PanelSettings {
    pub(super) fn validate(self) -> Result<(), String> {
        if self.gap > 24 {
            return Err("面板间距需为 0–24".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, DEFAULT, Theme};

    #[test]
    fn panel_changes_are_local_and_do_not_follow_theme_imports() {
        let mut c = Config::parse(DEFAULT).unwrap();
        assert_eq!(c.panels, PanelSettings::default());
        let original = c.clone();
        c.panels = PanelSettings {
            width: PanelWidth::Wide,
            gap: 24,
            accent_line: true,
            show_header: true,
        };
        let saved = c.edit(DEFAULT).unwrap();
        assert_eq!(Config::parse(&saved).unwrap(), c);
        let mut themed = original.clone();
        themed.set_theme(Theme::Graphite);
        c.set_appearance(themed.appearance());
        assert_ne!(c.panels, original.panels);
        c.panels = PanelSettings::default();
        assert_eq!(Config::parse(&c.edit(&saved).unwrap()).unwrap(), themed);
    }

    #[test]
    fn reject_invalid_panel_options() {
        for value in [
            "width='other'",
            "gap=25",
            "gap=-1",
            "accent_line=1",
            "show_header=1",
            "unknown=true",
        ] {
            assert!(
                Config::parse(&format!(
                    "gap=8\nbar=true\ncolumn_width=50\n[panels]\n{value}"
                ))
                .is_err()
            );
        }
    }
}
