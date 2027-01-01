//! Portable presentation only. Never serialize a Config or a widget instance here.
use crate::{
    Appearance, Center, Config, ExtensionRef, MAX_SHARE_BYTES, MAX_WIDGETS, PanelSettings,
    TabSettings, Theme, ThemeColors, TitleAction, Widget, WidgetStyle, WorkspaceLayout, Zone,
    layout,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopPreset {
    version: u8,
    theme: Theme,
    colors: ThemeColors,
    style: String,
    density: String,
    panels: PanelSettings,
    layout: Layout,
    bar: Bar,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    gap: i32,
    column_width: u8,
    width_presets: Vec<u8>,
    center: Center,
    center_single: bool,
    page_columns: bool,
    #[serde(
        deserialize_with = "layout::workspace_layouts",
        serialize_with = "write_modes"
    )]
    workspace_layouts: Vec<Option<WorkspaceLayout>>,
    tabs: TabSettings,
}

fn write_modes<S: serde::Serializer>(
    modes: &[Option<WorkspaceLayout>],
    s: S,
) -> Result<S::Ok, S::Error> {
    s.collect_seq(layout::workspace_layout_names(modes))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bar {
    visible: bool,
    floating: bool,
    margin: u8,
    radius: u8,
    media: bool,
    title_action: TitleAction,
    left: Vec<Entry>,
    middle: Vec<Entry>,
    right: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    target: Target,
    style: Option<WidgetStyle>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Target {
    Builtin { key: String },
    Extension { id: String, revision: String },
}

pub struct PresetPreview {
    pub candidate: Config,
    /// A conflict preserves all three zones, bar geometry and component styles together.
    pub conflicts: Vec<String>,
}

impl DesktopPreset {
    pub fn export(c: &Config) -> Result<String, String> {
        c.validate()?;
        let zone = |zone| {
            c.zone(zone)
                .iter()
                .filter_map(|&w| {
                    let target = match w {
                        Widget::Custom(id) => match c.custom(id).and_then(|w| w.extension.as_ref())
                        {
                            Some(r) => Target::Extension {
                                id: r.id.clone(),
                                revision: r.revision.clone(),
                            },
                            None => return None,
                        },
                        _ => Target::Builtin { key: w.key() },
                    };
                    Some(Entry {
                        target,
                        style: c.widget_styles.get(&w).cloned(),
                    })
                })
                .collect()
        };
        let value = Self {
            version: 1,
            theme: c.theme,
            colors: c.theme_colors,
            style: c.interface.style.clone(),
            density: c.interface.density.clone(),
            panels: c.panels,
            layout: Layout {
                gap: c.gap,
                column_width: c.column_width,
                width_presets: c.width_presets.clone(),
                center: c.center,
                center_single: c.center_single,
                page_columns: c.page_columns,
                workspace_layouts: c.workspace_layouts.clone(),
                tabs: c.tabs,
            },
            bar: Bar {
                visible: c.bar,
                floating: c.bar_floating,
                margin: c.bar_margin,
                radius: c.bar_radius,
                media: c.bar_media,
                title_action: c.title_action,
                left: zone(Zone::Left),
                middle: zone(Zone::Middle),
                right: zone(Zone::Right),
            },
        };
        toml::to_string_pretty(&value).map_err(|e| e.to_string())
    }

    pub fn preview(src: &str, local: &Config) -> Result<PresetPreview, String> {
        if src.len() > MAX_SHARE_BYTES {
            return Err("桌面预设不能超过 1 MiB".into());
        }
        let p: Self =
            toml::from_str(src).map_err(|e| format!("桌面预设格式错误，{}", e.message()))?;
        if p.version != 1 {
            return Err("不支持的桌面预设版本".into());
        }
        let mut c = local.clone();
        c.set_appearance(Appearance {
            preset: p.theme,
            colors: p.colors,
        });
        c.interface.style = p.style;
        c.interface.density = p.density;
        c.panels = p.panels;
        c.gap = p.layout.gap;
        c.column_width = p.layout.column_width;
        c.width_presets = p.layout.width_presets;
        c.center = p.layout.center;
        c.center_single = p.layout.center_single;
        c.page_columns = p.layout.page_columns;
        c.workspace_layouts = p.layout.workspace_layouts;
        c.tabs = p.layout.tabs;
        let conflicts = p.bar.resolve(&mut c)?;
        c.validate()?;
        Ok(PresetPreview {
            candidate: c,
            conflicts,
        })
    }
}

impl Bar {
    fn resolve(self, c: &mut Config) -> Result<Vec<String>, String> {
        if self.left.len() + self.middle.len() + self.right.len() > Widget::ALL.len() + MAX_WIDGETS
        {
            return Err("预设中的状态栏组件过多".into());
        }
        let mut conflicts = Vec::new();
        let mut seen = BTreeSet::new();
        let mut styles = c.widget_styles.clone();
        let mut zones = [vec![], vec![], vec![]];
        for (entries, zone) in [self.left, self.middle, self.right]
            .into_iter()
            .zip(&mut zones)
        {
            for entry in entries {
                if let Some(s) = &entry.style {
                    s.validate()?;
                }
                let widget = match entry.target {
                    Target::Builtin { key } => Widget::ALL
                        .into_iter()
                        .find(|w| w.key() == key)
                        .ok_or("预设包含未知的内置组件")?,
                    Target::Extension { id, revision } => {
                        ExtensionRef::validate_identity(&id, &revision)?;
                        let mut installed = c
                            .custom_widgets
                            .iter()
                            .filter_map(|w| {
                                let r = w.extension.as_ref()?;
                                (r.id == id).then_some((w.id, &r.revision))
                            })
                            .peekable();
                        let exists = installed.peek().is_some();
                        let mut matching = installed.filter(|(_, rev)| **rev == revision);
                        match (matching.next(), matching.next()) {
                            (Some((instance, _)), None)
                                if !seen.contains(&Widget::Custom(instance)) =>
                            {
                                Widget::Custom(instance)
                            }
                            other => {
                                let message = match other {
                                    (None, _) if !exists => "缺少扩展",
                                    (None, _) => "扩展内容不同",
                                    _ => "需要区分多个实例",
                                };
                                conflicts.push(format!("{message} · {id} ({})", &revision[..8]));
                                continue;
                            }
                        }
                    }
                };
                if !seen.insert(widget) {
                    return Err("预设包含重复的状态栏组件".into());
                }
                zone.push(widget);
                if let Some(s) = entry.style {
                    styles.insert(widget, s);
                } else {
                    styles.remove(&widget);
                }
            }
        }
        crate::bar::validate_shape(self.margin, self.radius)?;
        if conflicts.is_empty() {
            c.bar_margin = self.margin;
            c.bar_radius = self.radius;
            // Local-only widgets have no portable identity. Keep each receiver's
            // own widget in its zone without ever matching it to a sender.
            for (zone, entries) in Zone::ALL.into_iter().zip(&mut zones) {
                for (index, &w) in c.zone(zone).iter().enumerate() {
                    if let Widget::Custom(id) = w
                        && c.custom(id).is_some_and(|item| item.extension.is_none())
                    {
                        entries.insert(index.min(entries.len()), w);
                    }
                }
            }
            [c.widgets_left, c.widgets_middle, c.widgets] = zones;
            c.widget_styles = styles;
            c.bar = self.visible;
            c.bar_floating = self.floating;
            c.bar_media = self.media;
            c.title_action = self.title_action;
        }
        Ok(conflicts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT, WidgetPermission};

    fn extension(c: &mut Config, digit: char) -> Widget {
        let r = ExtensionRef {
            id: "org.example.listen".into(),
            version: "0.6.0".into(),
            revision: digit.to_string().repeat(64),
            permissions: vec![WidgetPermission::Media],
            ..Default::default()
        };
        Widget::Custom(c.add_extension(r, "private-name".into(), vec![]).unwrap())
    }

    #[test]
    fn portable_fields_roundtrip_without_private_data() {
        let mut source = Config::parse(DEFAULT).unwrap();
        source.set_theme(Theme::Ink);
        source.column_width = 67;
        source.set_workspace_layout(2, Some(WorkspaceLayout::Adaptive));
        source.workspace_names[1] = "private-workspace".into();
        source.panels.show_header = true;
        source.interface.text_percent = 125;
        source.bar_floating = true;
        let w = extension(&mut source, 'a');
        source.custom_widgets[0].script_enabled = true;
        source.place_widget(w, Some(Zone::Left), 1);
        source.widget_styles.insert(
            w,
            WidgetStyle {
                gap: 7,
                ..Default::default()
            },
        );
        let private = source.add_custom().unwrap();
        source.custom_mut(private).unwrap().label = "private-label".into();
        let src = DesktopPreset::export(&source).unwrap();
        for s in [
            "private-",
            "script",
            "permissions",
            "values",
            "rules",
            "text_percent",
            "widget_sources",
            "shortcuts",
            "groups",
            "workspace_names",
            "exe",
            "custom.",
        ] {
            assert!(!src.contains(s), "{s}");
        }
        assert_eq!(
            DesktopPreset::preview(&src, &source).unwrap().candidate,
            source
        );
        let mut local = Config::parse(DEFAULT).unwrap();
        let w = extension(&mut local, 'a');
        let local_widget = local.add_custom().unwrap();
        local.place_widget(Widget::Custom(local_widget), Some(Zone::Left), 1);
        local.set_border(true, Some("#123456".into()));
        let before = local.clone();
        let p = DesktopPreset::preview(&src, &local).unwrap();
        assert!(p.conflicts.is_empty());
        assert_eq!(local, before);
        let next = p.candidate;
        assert_eq!(
            next.widgets_left,
            [
                Widget::Launcher,
                Widget::Custom(local_widget),
                w,
                Widget::Workspaces
            ]
        );
        assert_eq!(next.widget_styles[&w].gap, 7);
        assert_eq!(next.effects.active_border, "#123456");
        assert_eq!(next.interface.text_percent, 100);
        assert_eq!(next.custom_widgets, local.custom_widgets);
        assert_eq!(next.theme, Theme::Ink);
        assert_eq!(next.workspace_layouts, source.workspace_layouts);
        assert_eq!(next.workspace_names, local.workspace_names);
        assert_eq!(Config::parse(&next.edit(DEFAULT).unwrap()).unwrap(), next);
    }

    #[test]
    fn incomplete_or_ambiguous_dependencies_keep_the_whole_local_bar() {
        let mut sender = Config::parse(DEFAULT).unwrap();
        sender.bar = false;
        sender.bar_margin = 22;
        sender.gap = 17;
        let w = extension(&mut sender, 'a');
        sender.place_widget(w, Some(Zone::Middle), 0);
        let src = DesktopPreset::export(&sender).unwrap();
        let mut local = Config::parse(DEFAULT).unwrap();
        for (add, reason) in [
            (None, "缺少扩展"),
            (Some('b'), "扩展内容不同"),
            (Some('a'), ""),
            (Some('a'), "多个实例"),
        ] {
            if let Some(digit) = add {
                extension(&mut local, digit);
            }
            let preview = DesktopPreset::preview(&src, &local).unwrap();
            if reason.is_empty() {
                assert!(preview.conflicts.is_empty());
                assert!(!preview.candidate.bar);
                assert_eq!(
                    preview.candidate.widgets_middle[0],
                    Widget::Custom(local.custom_widgets[1].id)
                );
            } else {
                assert!(preview.conflicts[0].contains(reason));
                let mut expected = local.clone();
                expected.gap = 17;
                assert_eq!(preview.candidate, expected);
            }
        }
    }

    #[test]
    fn reject_unknown_private_or_invalid_fields_before_staging() {
        let mut c = Config::parse(DEFAULT).unwrap();
        extension(&mut c, 'a');
        let src = DesktopPreset::export(&c).unwrap();
        for bad in [
            format!("script_enabled = true\n{src}"),
            src.replace("version = 1", "version = 9"),
            src.replace("column_width = 50", "column_width = 101"),
            src.replace("org.example.listen", "../invalid"),
            src.replace("launcher", "title"),
            src.replace("clock", "custom.missing"),
            src.replace(
                "kind = \"extension\"",
                "kind = \"extension\"\npermissions = []",
            ),
            " ".repeat(MAX_SHARE_BYTES + 1),
        ] {
            assert_ne!(bad, src);
            assert!(DesktopPreset::preview(&bad, &c).is_err());
        }
    }
}
