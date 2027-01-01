#![forbid(unsafe_code)]
mod bar;
mod builtin;
pub use builtin::builtin_settings;
pub mod services;
pub mod widget_data;
mod widget_settings;
pub use widget_settings::{
    SettingType, WidgetSetting, WidgetValue, WidgetValues, validate as validate_widget_settings,
};
mod build_source;
pub use build_source::BuildSource;
mod custom;
pub use custom::{
    Align as WidgetAlign, ChartType, CustomWidget, ExtensionProtocol, ExtensionRef, HostReady,
    Justify as WidgetJustify, MAX_SHARE_BYTES, MAX_WIDGET_SCRIPT_BYTES, MAX_WIDGET_SOURCES,
    MAX_WIDGETS, NodeKind, WIDGET_ICONS, WidgetAction, WidgetBinding, WidgetFill, WidgetId,
    WidgetLayout, WidgetNode, WidgetPermission, WidgetTone, validate_widget_nodes,
};
mod window_groups;
pub use bar::{TitleAction, Widget, WidgetStyle, Zone};
pub use window_groups::{WindowGroup, validate as validate_window_groups};
mod layout;
pub use layout::{Center, Placement, ResolvedWindow, WorkspaceLayout, validate_workspace_name};
mod panels;
mod preset;
pub use preset::{
    DesktopPreset, PresetMatch, PresetPart, PresetPreview, PresetSelection, PresetSlot,
};
pub mod shortcuts;
pub use panels::{PanelSettings, PanelWidth};
mod tabs;
mod theme;
pub use lattide_visual_effects::{Backdrop, CaptionCompat, Effects};
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub use tabs::{TabMode, TabSettings};
pub use theme::{Appearance, Interface, Rgb, ThemeColors};
pub const DEFAULT: &str = include_str!("../../../lattide.toml");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    SeaSalt,
    Graphite,
    Teal,
    Linen,
    Ink,
    Custom,
}
impl Theme {
    pub fn id(self) -> &'static str {
        match self {
            Self::SeaSalt => "sea-salt",
            Self::Graphite => "graphite",
            Self::Teal => "teal",
            Self::Linen => "linen",
            Self::Ink => "ink",
            Self::Custom => "custom",
        }
    }
    pub fn border_colors(self) -> (&'static str, &'static str) {
        match self {
            Self::SeaSalt => ("#98B4C8", "#414D58"),
            Self::Graphite => ("#B9AFE0", "#494654"),
            Self::Teal => ("#87BFB6", "#414F4E"),
            Self::Linen => ("#CDB994", "#504A40"),
            Self::Ink => ("#C3C3C0", "#484847"),
            Self::Custom => ("#98B4C8", "#414D58"),
        }
    }
}

fn enabled() -> bool {
    true
}
fn bar_margin() -> u8 {
    8
}
fn bar_radius() -> u8 {
    16
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub theme_colors: ThemeColors,
    #[serde(default)]
    pub interface: Interface,
    #[serde(skip)]
    border_overrides: [bool; 2],
    pub gap: i32,
    pub column_width: u8,
    #[serde(default)]
    pub center: Center,
    #[serde(default)]
    pub center_single: bool,
    #[serde(default = "layout::default_widths")]
    pub width_presets: Vec<u8>,
    #[serde(default)]
    pub dynamic_workspaces: bool,
    #[serde(default, deserialize_with = "layout::names")]
    pub workspace_names: [String; 9],
    #[serde(default, deserialize_with = "layout::workspace_layouts")]
    pub workspace_layouts: Vec<Option<WorkspaceLayout>>,
    #[serde(default = "enabled")]
    pub window_motion: bool,
    pub scroll_ms: Option<u16>,
    pub focus_ms: Option<u16>,
    pub resize_ms: Option<u16>,
    #[serde(default = "bar::left")]
    pub widgets_left: Vec<Widget>,
    #[serde(default = "bar::middle")]
    pub widgets_middle: Vec<Widget>,
    #[serde(default = "bar::right")]
    pub widgets: Vec<Widget>,
    #[serde(
        default = "build_source::default_source",
        deserialize_with = "build_source::deserialize"
    )]
    pub build_source: Option<BuildSource>,
    #[serde(default = "enabled")]
    pub external_enabled: bool,
    #[serde(default)]
    pub widget_sources: Vec<BuildSource>,
    #[serde(default)]
    pub custom_widgets: Vec<CustomWidget>,
    #[serde(default)]
    pub builtin_settings: std::collections::BTreeMap<Widget, WidgetValues>,
    #[serde(default)]
    pub widget_styles: std::collections::BTreeMap<Widget, WidgetStyle>,
    #[serde(default)]
    pub title_action: TitleAction,
    pub bar: bool,
    #[serde(default)]
    pub page_columns: bool,
    #[serde(default = "enabled")]
    pub lock_tiled_size: bool,
    #[serde(default = "enabled")]
    pub key_echo: bool,
    #[serde(default = "enabled")]
    pub bar_media: bool,
    #[serde(default)]
    pub bar_floating: bool,
    #[serde(default = "bar_margin")]
    pub bar_margin: u8,
    #[serde(default = "bar_radius")]
    pub bar_radius: u8,
    #[serde(default)]
    pub launcher_icons: bool,
    #[serde(default)]
    pub effects: Effects,
    #[serde(default)]
    pub tabs: TabSettings,
    #[serde(default)]
    pub panels: PanelSettings,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub window_groups: Vec<WindowGroup>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub shortcuts: shortcuts::Overrides,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub exe: String,
    pub title: Option<String>,
    pub class: Option<String>,
    #[serde(flatten)]
    pub style: Style,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub name: String,
    pub apps: Vec<String>,
    #[serde(flatten)]
    pub style: Style,
}
impl Group {
    pub fn matches(&self, exe: &str) -> bool {
        self.apps.iter().any(|a| a.eq_ignore_ascii_case(exe))
    }
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub workspace: Option<u8>,
    pub column_width: Option<u8>,
    pub placement: Option<Placement>,
    pub focus_on_open: Option<bool>,
    pub enabled: Option<bool>,
    pub active_backdrop: Option<Backdrop>,
    pub inactive_backdrop: Option<Backdrop>,
    pub floating: Option<bool>,
    pub active: Option<u8>,
    pub inactive: Option<u8>,
    pub dim: Option<u8>,
    pub corner_radius: Option<u8>,
    pub caption_compat: Option<bool>,
    pub backdrop: Option<Backdrop>,
    pub active_border: Option<String>,
    pub inactive_border: Option<String>,
    pub animation_ms: Option<u16>,
}
impl Style {
    fn apply(&self, e: &mut Effects) {
        macro_rules! set {
            ($($field:ident),*) => {
                $(if let Some(value) = &self.$field {
                    e.$field = value.clone();
                })*
            }
        }
        if self.backdrop.is_some() {
            e.active_backdrop = None;
            e.inactive_backdrop = None;
        }
        if self.active_backdrop.is_some() {
            e.active_backdrop = self.active_backdrop;
        }
        if self.inactive_backdrop.is_some() {
            e.inactive_backdrop = self.inactive_backdrop;
        }
        if let Some(compat) = self.caption_compat {
            e.caption_compat = if compat {
                CaptionCompat::Force
            } else {
                CaptionCompat::Off
            };
        }
        set!(
            enabled,
            active,
            inactive,
            dim,
            corner_radius,
            backdrop,
            active_border,
            inactive_border,
            animation_ms
        );
    }
}
impl Config {
    pub fn group(&self, exe: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.matches(exe))
    }
    pub fn group_scope(&self, i: usize) -> (bool, Effects) {
        let mut e = self.effects.clone();
        if let Some(g) = self.groups.get(i) {
            g.style.apply(&mut e);
            return (g.style.floating.unwrap_or(false), e);
        }
        (false, e)
    }
    pub fn resolve(&self, exe: &str) -> (bool, Effects) {
        let r = self.resolve_window(exe, "", "");
        (r.floating, r.effects)
    }
    /// Values visible when editing one rule, before any subsequent overrides.
    pub fn scope(&self, index: Option<usize>) -> (bool, Effects) {
        if let Some(i) = index
            && let Some(rule) = self.rules.get(i)
        {
            let r = self.resolve_rules(
                &rule.exe,
                rule.title.as_deref().unwrap_or_default(),
                rule.class.as_deref().unwrap_or_default(),
                &self.rules[..=i],
            );
            (r.floating, r.effects)
        } else {
            (false, self.effects.clone())
        }
    }
    pub fn parse(src: &str) -> Result<Self, String> {
        let mut c: Self = toml::from_str(src).map_err(|e| e.to_string())?;
        let raw: toml::Table = toml::from_str(src).map_err(|e| e.to_string())?;
        let effects_table = raw.get("effects").and_then(toml::Value::as_table);
        c.border_overrides = ["active_border", "inactive_border"]
            .map(|key| effects_table.is_some_and(|t| t.contains_key(key)));
        c.set_appearance(c.appearance());
        c.validate()?;
        Ok(c)
    }

    fn validate(&self) -> Result<(), String> {
        if !(0..=64).contains(&self.gap) || !(20..=100).contains(&self.column_width) {
            return Err("间距需为 0–64，列宽为 20–100".into());
        }
        bar::validate_shape(self.bar_margin, self.bar_radius)?;
        self.validate_layout()?;
        window_groups::validate(&self.window_groups)?;
        self.effects.validate()?;
        self.tabs.validate()?;
        self.panels.validate()?;
        self.interface.validate()?;
        shortcuts::resolve(&self.shortcuts)?;
        self.validate_rules()?;
        Ok(())
    }
    pub fn validate_rules(&self) -> Result<(), String> {
        let mut names = std::collections::HashSet::new();
        let mut apps = std::collections::HashSet::new();
        for (i, g) in self.groups.iter().enumerate() {
            if g.name.trim().is_empty() || !names.insert(g.name.trim().to_lowercase()) {
                return Err("分组名不能为空或重复".into());
            }
            for a in &g.apps {
                if a.is_empty()
                    || a.trim() != a
                    || a.contains([',', '，', '/', '\\'])
                    || !apps.insert(a.to_ascii_lowercase())
                {
                    return Err(format!("无效或重复的分组成员 {a}"));
                }
            }
            g.style.validate_layout()?;
            self.group_scope(i).1.validate()?;
        }
        for r in &self.rules {
            if r.exe.trim().is_empty() {
                return Err("请填写程序文件名".into());
            }
            if [r.class.as_deref(), r.title.as_deref()]
                .into_iter()
                .flatten()
                .any(|s| s.trim().is_empty())
            {
                return Err("标题和窗口类匹配条件不能为空白".into());
            }
            r.style.validate_layout()?;
            let mut e = self.effects.clone();
            r.style.apply(&mut e);
            e.validate()?;
        }
        Ok(())
    }
    pub fn edit(&self, src: &str) -> Result<String, String> {
        use toml_edit::{DocumentMut, value};
        self.validate_widgets()?;
        let mut d = src.parse::<DocumentMut>().map_err(|e| e.to_string())?;
        let old = Self::parse(src)?;
        self.edit_layout(&old, &mut d)?;
        self.edit_builtin_settings(&old, &mut d)?;
        for (name, new, prior) in [
            ("center_single", self.center_single, old.center_single),
            (
                "dynamic_workspaces",
                self.dynamic_workspaces,
                old.dynamic_workspaces,
            ),
            ("lock_tiled_size", self.lock_tiled_size, old.lock_tiled_size),
            ("window_motion", self.window_motion, old.window_motion),
            ("page_columns", self.page_columns, old.page_columns),
            ("key_echo", self.key_echo, old.key_echo),
            ("bar_media", self.bar_media, old.bar_media),
            (
                "external_enabled",
                self.external_enabled,
                old.external_enabled,
            ),
        ] {
            if new != prior {
                d[name] = value(new);
            }
        }
        if self.theme != old.theme {
            d["theme"] = value(self.theme.id());
        }
        if self.bar != old.bar {
            d["bar"] = value(self.bar);
        }
        if self.bar_floating != old.bar_floating {
            d["bar_floating"] = value(self.bar_floating);
        }
        if self.bar_margin != old.bar_margin {
            d["bar_margin"] = value(i64::from(self.bar_margin));
        }
        if self.bar_radius != old.bar_radius {
            d["bar_radius"] = value(i64::from(self.bar_radius));
        }
        if self.launcher_icons != old.launcher_icons {
            d["launcher_icons"] = value(self.launcher_icons);
        }
        if self.gap != old.gap {
            d["gap"] = value(i64::from(self.gap));
        }
        if self.column_width != old.column_width {
            d["column_width"] = value(i64::from(self.column_width));
        }
        edit_section(
            &mut d,
            "theme_colors",
            &old.theme_colors,
            &self.theme_colors,
        )?;
        if self.theme_colors == ThemeColors::default() && old.theme_colors != self.theme_colors {
            d.remove("theme_colors");
        }
        // Omitted borders are derived, so a theme change alone must not add an effects table.
        let mut baseline = old.effects.clone();
        if !self.border_overrides[0] {
            baseline
                .active_border
                .clone_from(&self.effects.active_border);
        }
        if !self.border_overrides[1] {
            baseline
                .inactive_border
                .clone_from(&self.effects.inactive_border);
        }
        edit_section(&mut d, "effects", &baseline, &self.effects)?;
        for (i, (name, color)) in [
            ("active_border", &self.effects.active_border),
            ("inactive_border", &self.effects.inactive_border),
        ]
        .into_iter()
        .enumerate()
        {
            if self.border_overrides[i] && !old.border_overrides[i] {
                if !d.contains_key("effects") {
                    d["effects"] = toml_edit::Item::Table(Default::default());
                }
                d["effects"][name] = value(color.as_str());
            } else if !self.border_overrides[i]
                && let Some(t) = d.get_mut("effects").and_then(|v| v.as_table_like_mut())
            {
                t.remove(name);
            }
        }
        edit_section(&mut d, "interface", &old.interface, &self.interface)?;
        edit_section(&mut d, "panels", &old.panels, &self.panels)?;
        edit_section(&mut d, "tabs", &old.tabs, &self.tabs)?;
        if self.shortcuts != old.shortcuts {
            if !d.contains_key("shortcuts") {
                d["shortcuts"] = toml_edit::Item::Table(Default::default());
            }
            let table = d["shortcuts"]
                .as_table_like_mut()
                .ok_or("快捷键表格式错误")?;
            for key in old.shortcuts.keys() {
                if !self.shortcuts.contains_key(key) {
                    table.remove(key);
                }
            }
            for (key, v) in &self.shortcuts {
                if old.shortcuts.get(key) != Some(v) {
                    table.insert(key, value(v));
                }
            }
        }
        macro_rules! update_tables {
            ($key:ident) => {{
                let key = stringify!($key);
                if self.$key != old.$key {
                    if self.$key.is_empty() {
                        d.remove(key);
                    } else {
                        let mut tables = toml_edit::ArrayOfTables::new();
                        for (i, rule) in self.$key.iter().enumerate() {
                            if old.$key.get(i) == Some(rule)
                                && let Some(table) = d
                                    .get(key)
                                    .and_then(|v| v.as_array_of_tables())
                                    .and_then(|a| a.get(i))
                            {
                                tables.push(table.clone());
                            } else {
                                tables.push(new_table(rule)?);
                            }
                        }
                        d[key] = toml_edit::Item::ArrayOfTables(tables);
                    }
                }
            }};
        }
        update_tables!(groups);
        update_tables!(window_groups);
        update_tables!(rules);
        update_tables!(custom_widgets);
        let result = d.to_string();
        if Self::parse(&result)? != *self {
            return Err("无法无损写入当前配置".into());
        }
        Ok(result)
    }
}
// Positions from the standalone document would interleave nested tables of
// different widget instances when inserted into the same array.
fn new_table(entry: &impl serde::Serialize) -> Result<toml_edit::Table, String> {
    use toml_edit::visit_mut::{self, VisitMut};
    struct ClearPositions;
    impl VisitMut for ClearPositions {
        fn visit_table_mut(&mut self, table: &mut toml_edit::Table) {
            table.set_position(None);
            visit_mut::visit_table_mut(self, table);
        }
    }
    let text = toml::to_string(entry).map_err(|e| e.to_string())?;
    let mut table = text
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| e.to_string())?
        .into_table();
    ClearPositions.visit_table_mut(&mut table);
    Ok(table)
}

/// Update changed fields without materializing omitted defaults.
fn edit_section<T: serde::Serialize + PartialEq>(
    d: &mut toml_edit::DocumentMut,
    key: &str,
    old: &T,
    new: &T,
) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    if !d.contains_key(key) {
        d[key] = toml_edit::Item::Table(Default::default());
    }
    let section = d[key]
        .as_table_like_mut()
        .ok_or_else(|| format!("{key} 表格式错误"))?;
    edit_fields(section, key, old, new)
}

fn edit_fields<T: serde::Serialize>(
    section: &mut dyn toml_edit::TableLike,
    key: &str,
    old: &T,
    new: &T,
) -> Result<(), String> {
    use toml_edit::value;
    let before = toml::Table::try_from(old).map_err(|e| e.to_string())?;
    let after = toml::Table::try_from(new).map_err(|e| e.to_string())?;
    for name in before.keys().filter(|k| !after.contains_key(*k)) {
        section.remove(name);
    }
    for (name, field) in after {
        if before.get(&name) == Some(&field) {
            continue;
        }
        let next = match field {
            toml::Value::Boolean(v) => value(v),
            toml::Value::String(v) => value(v),
            toml::Value::Integer(v) => value(v),
            _ => return Err(format!("不支持的字段 {key}.{name}")),
        };
        section.insert(&name, next);
    }
    Ok(())
}

pub fn path() -> PathBuf {
    std::env::var_os("LATTIDE_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into()))
                .join("Lattide/lattide.toml")
        })
}
pub fn parent(p: &Path) -> &Path {
    p.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}
pub fn open(p: &Path) -> Result<String, String> {
    if !p.try_exists().map_err(err)? {
        fs::create_dir_all(parent(p)).map_err(err)?;
        let mut t = tempfile::NamedTempFile::new_in(parent(p)).map_err(err)?;
        t.write_all(DEFAULT.as_bytes()).map_err(err)?;
        if let Err(e) = t.persist_noclobber(p)
            && !p.exists()
        {
            return Err(e.to_string());
        }
    }
    fs::read_to_string(p).map_err(err)
}
fn err(e: std::io::Error) -> String {
    e.to_string()
}
pub fn save(p: &Path, src: &str, c: &Config) -> Result<String, String> {
    lock_directory(p)?.save(src, c)
}

/// Serialize the final optimistic check, atomic replacement and snapshot
/// retirement across settings, workbench and maintenance processes.
pub struct DirectoryLock<'a> {
    config: &'a Path,
    _file: fs::File,
}

pub fn lock_directory(p: &Path) -> Result<DirectoryLock<'_>, String> {
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(parent(p).join(".lattide.lock"))
        .map_err(err)?;
    file.try_lock()
        .map_err(|e| format!("配置正由其他操作使用，请稍后重试 · {e}"))?;
    Ok(DirectoryLock {
        config: p,
        _file: file,
    })
}

impl DirectoryLock<'_> {
    pub fn save(&self, src: &str, c: &Config) -> Result<String, String> {
        let p = self.config;
        let updated = c.edit(src)?;
        let mut t = tempfile::NamedTempFile::new_in(parent(p)).map_err(err)?;
        t.write_all(updated.as_bytes()).map_err(err)?;
        t.as_file().sync_all().map_err(err)?;
        if fs::read_to_string(p).map_err(err)? != src {
            return Err("文件已更改，请重新加载".into());
        }
        t.persist(p).map_err(|e| e.to_string())?;
        Ok(updated)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules() {
        let c = Config::parse(DEFAULT).unwrap();
        assert!(c.resolve("taskmgr.exe").0);
        assert_eq!(c.resolve("WINDOWSTERMINAL.EXE").1.inactive, 92);
        for s in [
            "dim = 90",
            "corner_radius=33",
            "inactive = 0",
            "active_border = 'red'",
            "typo = 1",
        ] {
            assert!(Config::parse(&format!("{DEFAULT}\n[[rules]]\nexe='x'\n{s}")).is_err());
        }
    }
    #[test]
    fn ordered_overrides_and_edits() {
        let src = format!("{DEFAULT}\n[[rules]]\nexe='windowsterminal.exe'\nactive=80\ndim=25\n");
        let mut c = Config::parse(&src).unwrap();
        assert_eq!(c.scope(Some(1)).1.active, 96);
        let e = c.resolve("WindowsTerminal.exe").1;
        assert_eq!((e.active, e.inactive, e.dim), (80, 92, 25));
        c.rules.remove(0);
        c.set_border(true, Some("#ffffff".into()));
        c.effects.animation_ms = 0;
        let text = c.edit(&src).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), c);
        c.rules.clear();
        assert!(!c.edit(&text).unwrap().contains("[[rules]]"));
    }
    #[test]
    fn default_effects_and_inline_table() {
        for table in ["", "effects={active=100}"] {
            let src = format!("gap=1\nbar=false\ncolumn_width=40\n{table}\n");
            let mut c = Config::parse(&src).unwrap();
            c.effects.dim = 19;
            assert_eq!(Config::parse(&c.edit(&src).unwrap()).unwrap(), c);
        }
    }
    #[test]
    fn upgrade_legacy_file() {
        let src = DEFAULT.split("[shortcuts]").next().unwrap();
        let mut c = Config::parse(src).unwrap();
        c.shortcuts
            .insert("focus_left".into(), "Ctrl+Shift+F9".into());
        let text = c.edit(src).unwrap();
        assert!(text.starts_with(&src.trim_end().replace("\r\n", "\n")));
        assert_eq!(Config::parse(&text).unwrap(), c);
        c.shortcuts.clear();
        assert_eq!(Config::parse(&c.edit(&text).unwrap()).unwrap(), c);
    }
    #[test]
    fn concurrent_edit() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("test.toml");
        let s = open(&p).unwrap();
        let mut c = Config::parse(&s).unwrap();
        c.gap = 25;
        c.effects.active = 100;
        c.effects.backdrop = Backdrop::Off;
        let updated = save(&p, &s, &c).unwrap();
        assert!(updated.contains("# 同一程序"));
        assert!(save(&p, &s, &c).is_err());
        assert_eq!(Config::parse(&open(&p).unwrap()).unwrap(), c);
    }
}

#[test]
fn inheritance_and_legacy_material() {
    let src = r#"gap=10
column_width=50
bar=true
[effects]
backdrop="mica"
inactive_backdrop="off"
[[groups]]
name="Team"
apps=["a.exe","b.exe","c.exe"]
active=78
inactive_backdrop="acrylic"
enabled=false
[[rules]]
exe="A.exe"
active_backdrop="off"
enabled=true
[[rules]]
exe="B.exe"
backdrop="mica"
"#;
    let mut c = Config::parse(src).unwrap();
    let (_, e) = c.resolve("a.exe");
    assert!(e.enabled);
    assert_eq!(
        (e.active, e.material(true), e.material(false)),
        (78, Backdrop::Off, Backdrop::Acrylic)
    );
    let (_, b) = c.resolve("b.exe");
    assert!(!b.enabled);
    assert_eq!(b.material(false), Backdrop::Mica);
    assert_eq!(c.resolve("other").1.material(false), Backdrop::Off);
    c.groups[0].style.active = Some(100);
    c.effects.inactive_backdrop = None;
    c.effects.enabled = false;
    let output = c.edit(src).unwrap();
    assert_eq!(Config::parse(&output).unwrap(), c);
    assert!(Config::parse(&src.replace("c.exe", "A.EXE")).is_err());
    assert!(Config::parse(&src.replace("active=78", "typo=78")).is_err());
    assert!(Config::parse(&src.replace("active=78", "active=0")).is_err());
}

#[test]
fn legacy_shell_preferences() {
    let src = "gap=6
column_width=50
bar=true
# keep
[effects]
active=92
";
    let mut c = Config::parse(src).unwrap();
    assert!(!c.launcher_icons && !c.bar_floating);
    assert_eq!(c.edit(src).unwrap(), src);
    c.bar_floating = true;
    c.bar_radius = 18;
    c.bar_margin = 12;
    c.launcher_icons = true;
    let edited = c.edit(src).unwrap();
    assert!(edited.contains("# keep"));
    assert_eq!(Config::parse(&edited).unwrap(), c);
    for line in [
        "bar_margin=0",
        "bar_margin=33",
        "bar_radius=1",
        "bar_radius=19",
    ] {
        assert!(Config::parse(&format!("{line}\n{src}")).is_err());
    }
}

#[test]
fn caption_compatibility_is_scoped_and_overridable() {
    let mut c = Config::parse(DEFAULT).unwrap();
    assert_eq!(c.effects.caption_compat, CaptionCompat::Auto);
    assert_eq!(
        c.resolve("EXPLORER.exe").1.caption_compat,
        CaptionCompat::Force
    );
    assert_eq!(
        c.resolve("Notepad.exe").1.caption_compat,
        CaptionCompat::Force
    );
    assert_eq!(
        c.resolve("chrome.exe").1.caption_compat,
        CaptionCompat::Auto
    );

    let explicit_on = Config::parse(&format!("{DEFAULT}\n[effects]\ncaption_compat = true\n"));
    assert!(explicit_on.is_err()); // duplicate [effects] table in DEFAULT
    let global_on =
        Config::parse(&DEFAULT.replacen("[effects]", "[effects]\ncaption_compat = true", 1))
            .unwrap();
    assert_eq!(global_on.effects.caption_compat, CaptionCompat::Auto);
    assert_eq!(
        global_on.resolve("chrome.exe").1.caption_compat,
        CaptionCompat::Auto
    );
    assert_eq!(
        global_on.resolve("explorer.exe").1.caption_compat,
        CaptionCompat::Force
    );

    let global_off =
        Config::parse(&DEFAULT.replacen("[effects]", "[effects]\ncaption_compat = false", 1))
            .unwrap();
    assert_eq!(global_off.effects.caption_compat, CaptionCompat::Off);
    assert_eq!(
        global_off.resolve("explorer.exe").1.caption_compat,
        CaptionCompat::Off
    );
    assert_eq!(
        global_off.resolve("notepad.exe").1.caption_compat,
        CaptionCompat::Off
    );

    let overridden = Config::parse(&format!(
        "{DEFAULT}\n[[rules]]\nexe='explorer.exe'\ncaption_compat=false\n[[rules]]\nexe='chrome.exe'\ncaption_compat=true\n"
    ))
    .unwrap();
    assert_eq!(
        overridden.resolve("explorer.exe").1.caption_compat,
        CaptionCompat::Off
    );
    assert_eq!(
        overridden.resolve("chrome.exe").1.caption_compat,
        CaptionCompat::Force
    );

    c.effects.caption_compat = CaptionCompat::Off;
    let edited = c.edit(DEFAULT).unwrap();
    assert!(edited.contains("caption_compat = false"));
    assert_eq!(Config::parse(&edited).unwrap(), c);
    c.effects.caption_compat = CaptionCompat::Auto;
    let reenabled = c.edit(&edited).unwrap();
    assert!(reenabled.contains("caption_compat = true"));
    assert_eq!(Config::parse(&reenabled).unwrap(), c);
}

#[test]
fn switching_theme_preserves_custom_effects_and_timing() {
    let source = "gap = 6
column_width = 50
bar = false
scroll_ms = 219 # custom
[effects]
corner_radius = 14
";
    let mut config = Config::parse(source).unwrap();
    assert_eq!(config.theme, Theme::SeaSalt);
    assert!(config.window_motion);
    assert_eq!(config.effects.active_border, "#98B4C8");
    assert_eq!(config.effects.inactive_border, "#414D58");
    config.set_theme(Theme::Graphite);
    assert!(config.window_motion);
    config.window_motion = false;
    assert_eq!(config.effects.active_border, "#B9AFE0");
    assert_eq!(config.effects.inactive_border, "#494654");
    let updated = config.edit(source).unwrap();
    assert!(updated.contains("219 # custom"));
    assert!(!updated.contains("active_border"));
    assert_eq!(Config::parse(&updated).unwrap(), config);
    config.set_theme(Theme::Teal);
    assert!(!config.window_motion);
    assert_eq!(config.effects.active_border, "#87BFB6");
    assert_eq!(
        Config::parse(&config.edit(&updated).unwrap()).unwrap(),
        config
    );
    config.set_border(true, Some("#123456".into()));
    config.set_theme(Theme::Graphite);
    assert_eq!(config.effects.active_border, "#123456");
    let custom = config.edit(&updated).unwrap();
    assert_eq!(Config::parse(&custom).unwrap(), config);
    assert!(Config::parse(&updated.replace("graphite", "unknown")).is_err());
}
