//! Portable presentation only. Never serialize a Config or a widget instance here.
use crate::{
    Appearance, Center, Config, ExtensionRef, MAX_SHARE_BYTES, MAX_WIDGETS, PanelSettings,
    TabSettings, Theme, ThemeColors, TitleAction, Widget, WidgetId, WidgetStyle, WorkspaceLayout,
    Zone, layout,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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

/// Receiver choices never become part of the portable file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PresetPart {
    Theme,
    Interface,
    Panels,
    Spacing,
    Columns,
    Workspaces,
    Tabs,
    Bar,
}

#[derive(Default, Clone, PartialEq, Eq)]
pub struct PresetSelection {
    pub excluded: BTreeSet<PresetPart>,
    /// Ordinal among extension slots, independent of the receiver's widget IDs.
    pub bindings: BTreeMap<usize, WidgetId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetMatch {
    Missing,
    DifferentContent,
    Insufficient,
    Choose,
    Unique,
}

pub struct PresetSlot {
    pub zone: Zone,
    pub position: usize,
    pub package: String,
    pub candidates: Vec<WidgetId>,
    pub revision: String,
    pub required: usize,
    pub state: PresetMatch,
}

pub struct PresetPreview {
    pub slots: Vec<PresetSlot>,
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
        Self::parse(src)?.merge(local, &PresetSelection::default())
    }

    pub fn parse(src: &str) -> Result<Self, String> {
        if src.len() > MAX_SHARE_BYTES {
            return Err("桌面预设不能超过 1 MiB".into());
        }
        let p: Self =
            toml::from_str(src).map_err(|e| format!("桌面预设格式错误，{}", e.message()))?;
        if p.version != 1 {
            return Err("不支持的桌面预设版本".into());
        }
        Ok(p)
    }

    pub fn merge(
        &self,
        local: &Config,
        selection: &PresetSelection,
    ) -> Result<PresetPreview, String> {
        use PresetPart::*;
        let take = |part| !selection.excluded.contains(&part);
        let mut c = local.clone();
        if take(Theme) {
            c.set_appearance(Appearance {
                preset: self.theme,
                colors: self.colors,
            });
        }
        if take(Interface) {
            c.interface.style.clone_from(&self.style);
            c.interface.density.clone_from(&self.density);
        }
        if take(Panels) {
            c.panels = self.panels;
        }
        if take(Spacing) {
            c.gap = self.layout.gap;
        }
        if take(Columns) {
            c.column_width = self.layout.column_width;
            c.width_presets.clone_from(&self.layout.width_presets);
            c.center = self.layout.center;
            c.center_single = self.layout.center_single;
        }
        if take(Workspaces) {
            c.page_columns = self.layout.page_columns;
            c.workspace_layouts
                .clone_from(&self.layout.workspace_layouts);
        }
        if take(Tabs) {
            c.tabs = self.layout.tabs;
        }
        let mut preview = PresetPreview {
            candidate: c,
            slots: vec![],
            conflicts: vec![],
        };
        if take(Bar) {
            self.bar.resolve(&mut preview, &selection.bindings)?;
        }
        preview.candidate.validate()?;
        Ok(preview)
    }
}

impl PresetPreview {
    /// First slot ordinal and demand for each distinct package, in bar order.
    pub fn dependencies(&self) -> impl Iterator<Item = (usize, &PresetSlot)> {
        let mut seen = BTreeSet::new();
        self.slots
            .iter()
            .enumerate()
            .filter(move |(_, slot)| seen.insert((&slot.package, &slot.revision)))
    }
}

impl PresetSlot {
    pub fn missing(&self) -> usize {
        self.required.saturating_sub(self.candidates.len())
    }

    pub fn matches(&self, r: &ExtensionRef) -> bool {
        self.package == r.id && self.revision == r.revision
    }

    pub fn needs_choice(&self) -> bool {
        self.required > 1 || self.candidates.len() > 1
    }

    pub fn reason(&self) -> &'static str {
        match self.state {
            PresetMatch::Missing => "缺少扩展",
            PresetMatch::DifferentContent => "扩展内容不同",
            PresetMatch::Insufficient => "同版实例数量不足",
            PresetMatch::Choose => "需要区分多个实例",
            PresetMatch::Unique => "已匹配",
        }
    }

    fn new(
        c: &Config,
        zone: Zone,
        position: usize,
        id: &str,
        revision: &str,
        needed: usize,
    ) -> Result<Self, String> {
        ExtensionRef::validate_identity(id, revision)?;
        let mut installed = false;
        let mut candidates = Vec::new();
        for w in &c.custom_widgets {
            if let Some(r) = &w.extension
                && r.id == id
            {
                installed = true;
                if r.revision == revision {
                    candidates.push(w.id);
                }
            }
        }
        let state = match candidates.len() {
            0 if !installed => PresetMatch::Missing,
            0 => PresetMatch::DifferentContent,
            n if n < needed => PresetMatch::Insufficient,
            1 => PresetMatch::Unique,
            _ => PresetMatch::Choose,
        };
        Ok(Self {
            zone,
            position,
            package: id.to_owned(),
            revision: revision.to_owned(),
            required: needed,
            state,
            candidates,
        })
    }

    fn resolve(&self, selected: Option<WidgetId>) -> Result<Option<WidgetId>, String> {
        if let Some(id) = selected {
            if !self.candidates.contains(&id) {
                return Err("请选择内容一致的本机扩展实例".into());
            }
            return Ok(Some(id));
        }
        if self.state == PresetMatch::Unique {
            return Ok(Some(self.candidates[0]));
        }
        Ok(None)
    }
}

impl Bar {
    fn resolve(
        &self,
        preview: &mut PresetPreview,
        bindings: &BTreeMap<usize, WidgetId>,
    ) -> Result<(), String> {
        let PresetPreview {
            candidate: c,
            slots,
            conflicts,
        } = preview;
        let areas = [&self.left, &self.middle, &self.right];
        if areas.iter().map(|zone| zone.len()).sum::<usize>() > Widget::ALL.len() + MAX_WIDGETS {
            return Err("预设中的状态栏组件过多".into());
        }
        let mut counts = BTreeMap::new();
        let mut total = 0;
        for entry in areas.into_iter().flatten() {
            if let Target::Extension { id, revision } = &entry.target {
                *counts.entry((id, revision)).or_insert(0) += 1;
                total += 1;
            }
        }
        if total > MAX_WIDGETS || bindings.keys().any(|&n| n >= total) {
            return Err("预设的扩展位置无效".into());
        }
        let mut seen = BTreeSet::new();
        let mut unresolved = BTreeSet::new();
        let mut styles = c.widget_styles.clone();
        let mut zones = [vec![], vec![], vec![]];
        for ((area, entries), zone) in Zone::ALL.into_iter().zip(areas).zip(&mut zones) {
            for (position, entry) in entries.iter().enumerate() {
                if let Some(s) = &entry.style {
                    s.validate()?;
                }
                let widget = match &entry.target {
                    Target::Builtin { key } => Widget::ALL
                        .into_iter()
                        .find(|w| w.key() == *key)
                        .ok_or("预设包含未知的内置组件")?,
                    Target::Extension { id, revision } => {
                        let slot = PresetSlot::new(
                            c,
                            area,
                            position,
                            id,
                            revision,
                            counts[&(id, revision)],
                        )?;
                        let selected = bindings.get(&slots.len()).copied();
                        let instance = slot.resolve(selected)?;
                        if instance.is_none() && unresolved.insert((id, revision)) {
                            conflicts.push(format!(
                                "{} · {id} ({})",
                                slot.reason(),
                                &revision[..8]
                            ));
                        }
                        slots.push(slot);
                        let Some(instance) = instance else {
                            continue;
                        };
                        Widget::Custom(instance)
                    }
                };
                if !seen.insert(widget) {
                    return Err("同一状态栏组件不能占用多个位置".into());
                }
                zone.push(widget);
                if let Some(s) = &entry.style {
                    styles.insert(widget, s.clone());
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
        Ok(())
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
    fn dependencies_group_exact_content_and_preserve_slot_order() {
        let mut sender = Config::parse(DEFAULT).unwrap();
        let first = extension(&mut sender, 'a');
        extension(&mut sender, 'a');
        extension(&mut sender, 'a');
        let other = format!("{}b", "a".repeat(63));
        sender.custom_widgets[2]
            .extension
            .as_mut()
            .unwrap()
            .revision = other.clone();
        sender.place_widget(first, Some(Zone::Left), 0);
        let preset = DesktopPreset::parse(&DesktopPreset::export(&sender).unwrap()).unwrap();
        let mut local = Config::parse(DEFAULT).unwrap();
        let mut select = PresetSelection::default();
        let empty = preset.merge(&local, &select).unwrap();
        assert_eq!(empty.conflicts.len(), 2);
        assert_eq!(empty.slots[0].state, PresetMatch::Missing);
        assert_eq!(empty.slots[0].missing(), 2);
        assert_eq!(empty.slots[0].zone, Zone::Left);
        assert_eq!(empty.slots[0].position, 0);
        extension(&mut local, 'a');
        let preview = preset.merge(&local, &select).unwrap();
        let deps: Vec<_> = preview.dependencies().collect();
        assert_eq!(deps.len(), 2);
        assert_eq!(deps[0].0, 0);
        assert_eq!(deps[0].1.state, PresetMatch::Insufficient);
        assert_eq!(deps[0].1.missing(), 1);
        assert_eq!(deps[1].0, 2);
        assert_eq!(deps[1].1.revision, other);
        assert_eq!(deps[1].1.state, PresetMatch::DifferentContent);
        select.bindings.insert(2, local.custom_widgets[0].id);
        assert!(preset.merge(&local, &select).is_err());
        select.excluded.insert(PresetPart::Bar);
        assert_eq!(
            preset
                .merge(&local, &select)
                .unwrap()
                .dependencies()
                .count(),
            0
        );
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
    fn selection_uses_the_receivers_values_for_every_excluded_part() {
        use PresetPart::*;
        let mut local = Config::parse(DEFAULT).unwrap();
        local.interface.text_percent = 125;
        local.set_border(true, Some("#112233".into()));
        let mut source = local.clone();
        source.set_theme(crate::Theme::Ink);
        source.interface.density = "comfortable".into();
        source.interface.text_percent = 100;
        source.panels.show_header = true;
        source.gap = 23;
        source.column_width = 70;
        source.page_columns = true;
        source.tabs.height = 40;
        source.bar_floating = true;
        let preset = DesktopPreset::parse(&DesktopPreset::export(&source).unwrap()).unwrap();
        let parts = [
            Theme, Interface, Panels, Spacing, Columns, Workspaces, Tabs, Bar,
        ];
        for mask in 0..(1 << parts.len()) {
            let mut selection = PresetSelection::default();
            for (i, part) in parts.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    selection.excluded.insert(*part);
                }
            }
            let next = preset.merge(&local, &selection).unwrap().candidate;
            let changed = [
                next.theme != local.theme,
                next.interface != local.interface,
                next.panels != local.panels,
                next.gap != local.gap,
                next.column_width != local.column_width,
                next.page_columns != local.page_columns,
                next.tabs != local.tabs,
                next.bar_floating != local.bar_floating,
            ];
            assert_eq!(changed, parts.map(|p| !selection.excluded.contains(&p)));
            assert_eq!(next.interface.text_percent, 125);
            assert_eq!(next.effects.active_border, "#112233");
        }
    }

    #[test]
    fn stale_foreign_or_nonexistent_slot_bindings_are_not_accepted() {
        let mut sender = Config::parse(DEFAULT).unwrap();
        extension(&mut sender, 'a');
        let preset = DesktopPreset::parse(&DesktopPreset::export(&sender).unwrap()).unwrap();
        let mut receiver = Config::parse(DEFAULT).unwrap();
        let Widget::Custom(id) = extension(&mut receiver, 'b') else {
            unreachable!()
        };
        let mut selection = PresetSelection::default();
        selection.bindings.insert(0, id);
        assert!(preset.merge(&receiver, &selection).is_err());
        let current = receiver.custom_mut(id).unwrap().extension.as_mut().unwrap();
        current.revision = "a".repeat(64);
        assert!(preset.merge(&receiver, &selection).is_ok());
        selection.bindings.insert(2, id);
        assert!(preset.merge(&receiver, &selection).is_err());
        selection.bindings.remove(&2);
        receiver.remove_custom(id);
        assert!(preset.merge(&receiver, &selection).is_err());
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
