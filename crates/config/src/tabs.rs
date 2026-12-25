//! Presentation of a tabbed column. Other columns never reserve this space.
use crate::Backdrop;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TabMode {
    #[default]
    Tabbed,
    Stacked,
    Indicator,
    Hidden,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct TabSettings {
    pub mode: TabMode,
    pub hide_single: bool,
    pub icons: bool,
    pub height: u8,
    pub gap: u8,
    pub radius: u8,
    pub backdrop: Backdrop,
}

impl Default for TabSettings {
    fn default() -> Self {
        Self {
            mode: TabMode::Tabbed,
            hide_single: true,
            icons: true,
            height: 30,
            gap: 4,
            radius: 8,
            backdrop: Backdrop::Off,
        }
    }
}

impl TabSettings {
    pub(super) fn validate(self) -> Result<(), String> {
        if !(20..=56).contains(&self.height) || self.gap > 16 || self.radius > 24 {
            return Err("列标签高度需为 20–56，间距为 0–16，圆角为 0–24 像素".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;
    const BASE: &str = "gap=8\ncolumn_width=50\nbar=true\n";

    #[test]
    fn tab_defaults_and_incremental_edits() {
        let mut c = Config::parse(BASE).unwrap();
        assert_eq!(c.tabs, TabSettings::default());
        assert_eq!(c.edit(BASE).unwrap(), BASE);
        c.tabs.mode = TabMode::Stacked;
        let edited = c.edit(BASE).unwrap();
        assert!(edited.contains("[tabs]") && !edited.contains("hide_single"));
        let source = format!(
            "{BASE}tabs={{mode='indicator', hide_single=false}}\n# keep\n[effects]\nactive=95\n"
        );
        let mut c = Config::parse(&source).unwrap();
        assert!(!c.tabs.hide_single);
        assert_eq!(c.tabs.mode, TabMode::Indicator);
        c.tabs = TabSettings {
            mode: TabMode::Hidden,
            height: 56,
            gap: 0,
            radius: 24,
            icons: false,
            backdrop: Backdrop::Acrylic,
            ..c.tabs
        };
        let text = c.edit(&source).unwrap();
        assert!(text.contains("# keep"));
        assert_eq!(Config::parse(&text).unwrap(), c);
        assert_eq!(
            Config::parse(crate::DEFAULT).unwrap().tabs,
            TabSettings::default()
        );
    }

    #[test]
    fn invalid_tab_configuration() {
        for item in [
            "mode='unknown'",
            "backdrop='none'",
            "height=19",
            "height=57",
            "gap=17",
            "radius=25",
            "icon=true",
        ] {
            assert!(
                Config::parse(&format!("{BASE}[tabs]\n{item}")).is_err(),
                "{item}"
            );
        }
    }
}
