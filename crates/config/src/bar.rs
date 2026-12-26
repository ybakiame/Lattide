use super::Config;
use serde::Deserialize;
use toml_edit::{Array, DocumentMut, InlineTable, value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Widget {
    Launcher,
    Workspaces,
    Title,
    Media,
    Center,
    Clock,
    Cpu,
    Memory,
    Volume,
    Build,
}
use Widget::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TitleAction {
    #[default]
    Switcher,
    Sidebar,
    Overview,
}
impl TitleAction {
    pub fn key(self) -> &'static str {
        match self {
            Self::Switcher => "switcher",
            Self::Sidebar => "sidebar",
            Self::Overview => "overview",
        }
    }
}

impl Widget {
    pub const ALL: [Self; 10] = [
        Launcher, Workspaces, Title, Media, Center, Clock, Cpu, Memory, Volume, Build,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Launcher => "launcher",
            Workspaces => "workspaces",
            Title => "title",
            Media => "media",
            Center => "center",
            Clock => "clock",
            Cpu => "cpu",
            Memory => "memory",
            Volume => "volume",
            Build => "build",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Left,
    Middle,
    Right,
}
impl Zone {
    pub const ALL: [Self; 3] = [Self::Left, Self::Middle, Self::Right];
}

pub(super) fn left() -> Vec<Widget> {
    vec![Launcher, Workspaces]
}
pub(super) fn middle() -> Vec<Widget> {
    vec![Title]
}
pub(super) fn right() -> Vec<Widget> {
    vec![Media, Center, Clock]
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WidgetStyle {
    pub gap: u8,
    pub radius: u8,
    pub foreground: Option<String>,
    pub background: Option<String>,
}

impl Config {
    pub fn zone(&self, zone: Zone) -> &[Widget] {
        match zone {
            Zone::Left => &self.widgets_left,
            Zone::Middle => &self.widgets_middle,
            Zone::Right => &self.widgets,
        }
    }
    pub fn bar_zones(&self) -> [Vec<Widget>; 3] {
        Zone::ALL.map(|zone| {
            self.zone(zone)
                .iter()
                .copied()
                .filter(|w| *w != Media || self.bar_media)
                .collect()
        })
    }
    /// The target index is measured after removing the source.
    pub fn place_widget(&mut self, widget: Widget, zone: Option<Zone>, index: usize) {
        if widget == Media {
            self.bar_media = zone.is_some();
        }
        for (loc, list) in Zone::ALL.into_iter().zip([
            &mut self.widgets_left,
            &mut self.widgets_middle,
            &mut self.widgets,
        ]) {
            list.retain(|w| *w != widget);
            if Some(loc) == zone {
                let offset = list
                    .iter()
                    .enumerate()
                    .filter(|(_, w)| **w != Media || self.bar_media)
                    .nth(index)
                    .map_or(list.len(), |(i, _)| i);
                list.insert(offset, widget);
            }
        }
    }
    pub(super) fn validate_widgets(&self) -> Result<(), String> {
        let mut seen = Vec::new();
        for &widget in Zone::ALL.iter().flat_map(|&z| self.zone(z)) {
            if seen.contains(&widget) {
                return Err(format!("重复的状态栏组件 {}", widget.key()));
            }
            seen.push(widget);
        }
        for (w, s) in &self.widget_styles {
            if s.gap > 16
                || s.radius > 18
                || [&s.foreground, &s.background]
                    .into_iter()
                    .flatten()
                    .any(|v| lattide_visual_effects::border::colorref(v).is_none())
            {
                return Err(format!(
                    "{} 的间距应为 0–16，圆角为 0–18，颜色为 #RRGGBB",
                    w.key()
                ));
            }
        }
        Ok(())
    }
    pub(super) fn edit_widgets(&self, old: &Self, d: &mut DocumentMut) {
        if self.build_source != old.build_source {
            d["build_source"] = value(self.build_source.map_or_else(|| "off".into(), |s| s.name()));
        }
        if self.title_action != old.title_action {
            d["title_action"] = value(self.title_action.key());
        }
        for (zone, key) in Zone::ALL
            .into_iter()
            .zip(["widgets_left", "widgets_middle", "widgets"])
        {
            if self.zone(zone) != old.zone(zone) {
                d[key] = value(self.zone(zone).iter().map(|w| w.key()).collect::<Array>());
            }
        }
        for w in Widget::ALL {
            let style = self.widget_styles.get(&w);
            if style == old.widget_styles.get(&w) {
                continue;
            }
            if let Some(s) = style {
                let mut t = InlineTable::new();
                t.insert("gap", i64::from(s.gap).into());
                t.insert("radius", i64::from(s.radius).into());
                for (key, v) in [("foreground", &s.foreground), ("background", &s.background)] {
                    if let Some(v) = v {
                        t.insert(key, v.as_str().into());
                    }
                }
                d["widget_styles"][w.key()] = value(t);
            } else if let Some(t) = d
                .get_mut("widget_styles")
                .and_then(|i| i.as_table_like_mut())
            {
                t.remove(w.key());
                if t.is_empty() {
                    d.remove("widget_styles");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn positions_styles_and_hidden_media_roundtrip() {
        let src = format!("{}\n# end\n", crate::DEFAULT);
        let mut c = Config::parse(&src).unwrap();
        c.bar_media = false;
        c.place_widget(Clock, Some(Zone::Right), 0);
        c.place_widget(Title, Some(Zone::Left), 1);
        c.place_widget(Launcher, None, 0);
        c.widget_styles.insert(
            Clock,
            WidgetStyle {
                gap: 4,
                radius: 9,
                foreground: Some("#102030".into()),
                background: None,
            },
        );
        let saved = c.edit(&src).unwrap();
        let mut next = Config::parse(&saved).unwrap();
        assert_eq!(
            next.bar_zones(),
            [vec![Title, Workspaces], vec![], vec![Clock, Center]]
        );
        assert_eq!(next.widget_styles, c.widget_styles);
        next.place_widget(Media, Some(Zone::Middle), 0);
        next.widget_styles.clear();
        let reset = next.edit(&saved).unwrap();
        assert!(reset.contains("# end") && !reset.contains("widget_styles"));
        assert_eq!(Config::parse(&reset).unwrap().bar_zones()[1], [Media]);
    }
    #[test]
    fn volume_is_optional_and_roundtrips() {
        let mut c = Config::parse(crate::DEFAULT).unwrap();
        assert!(!c.bar_zones().concat().contains(&Volume));
        c.place_widget(Volume, Some(Zone::Left), 0);
        let saved = c.edit(crate::DEFAULT).unwrap();
        assert_eq!(Config::parse(&saved).unwrap().bar_zones()[0][0], Volume);
        assert!(Config::parse("widgets=['volume','volume']").is_err());
    }
    #[test]
    fn build_is_opt_in_and_follows_regular_widget_settings() {
        let mut c = Config::parse(crate::DEFAULT).unwrap();
        assert!(!c.bar_zones().concat().contains(&Build));
        c.place_widget(Build, Some(Zone::Right), 0);
        c.widget_styles.entry(Build).or_default().gap = 6;
        let saved = c.edit(crate::DEFAULT).unwrap();
        assert_eq!(Config::parse(&saved).unwrap(), c);
        c.place_widget(Build, None, 0);
        assert!(
            !Config::parse(&c.edit(&saved).unwrap())
                .unwrap()
                .bar_zones()
                .concat()
                .contains(&Build)
        );
    }
    #[test]
    fn reject_conflicts_and_invalid_styles() {
        for entry in [
            "widgets=['title']",
            "widget_styles.clock.gap=17",
            "widget_styles.title.radius=19",
            "widget_styles.cpu.background='red'",
            "widget_styles.unknown={}",
        ] {
            let src = format!(
                "{entry}\n{}",
                crate::DEFAULT
                    .lines()
                    .filter(|l| !l.starts_with("widgets ="))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            assert!(Config::parse(&src).is_err(), "{entry}");
        }
    }
}

#[test]
fn title_action_is_optional_and_roundtrips() {
    let src = "bar = true\ngap = 8\ncolumn_width = 50\n";
    let mut c = Config::parse(src).unwrap();
    assert_eq!(c.title_action, TitleAction::Switcher);
    for action in [TitleAction::Sidebar, TitleAction::Overview] {
        c.title_action = action;
        assert_eq!(
            Config::parse(&c.edit(src).unwrap()).unwrap().title_action,
            action
        );
    }
    assert!(Config::parse(&format!("{src}title_action = 'other'")).is_err());
}
