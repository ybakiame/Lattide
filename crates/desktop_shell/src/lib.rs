//! Desktop shell. Only start-menu entries discovered on disk can be launched.
pub mod audio;
#[cfg(windows)]
pub mod bar;
#[cfg(all(test, not(windows)))]
#[path = "bar/slots.rs"]
mod bar_slots;
#[cfg(windows)]
mod icon;
#[cfg(windows)]
pub mod layered;
#[cfg(windows)]
mod media;
pub mod switcher;
pub mod widget;
use lattide_config::{Appearance, Config, Rgb, Theme, ThemeColors};
use lattide_control::Snapshot;
use nsh_ui_palette::operator::{Colors, ThemeId};
use std::path::{Path, PathBuf};

/// RGB colours shared by the native status bar and its settings preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarPalette {
    pub base: u32,
    pub tab_active: u32,
    pub accent: u32,
    pub text: u32,
    pub muted: u32,
}

pub fn panel_colors(theme: Appearance, dark: bool) -> Colors {
    let id = match theme.preset {
        Theme::Minamo => ThemeId::Teal,
        Theme::Yunagi => ThemeId::Graphite,
    };
    id.tinted(
        dark,
        false,
        theme.colors.accent.map(Rgb::value),
        theme.colors.background.map(Rgb::value),
    )
}

pub fn bar_palette(theme: Appearance) -> BarPalette {
    if theme.colors == ThemeColors::default() {
        return preset_bar(theme.preset);
    }
    // Keep OKLCH derivation out of the native repaint loop.
    thread_local! {
        static LAST: std::cell::Cell<Option<(Appearance, BarPalette)>> = const { std::cell::Cell::new(None) };
    }
    LAST.with(|cache| {
        if let Some((key, value)) = cache.get()
            && key == theme
        {
            return value;
        }
        let value = if theme.colors.background.is_some() {
            let p = panel_colors(theme, true);
            BarPalette {
                base: p.background,
                tab_active: p.inset,
                accent: p.accent,
                text: p.text,
                muted: p.muted,
            }
        } else {
            let mut p = preset_bar(theme.preset);
            if let Some(accent) = theme.colors.accent {
                p.accent = nsh_ui_palette::operator::oklch::legible(
                    accent.value(),
                    &[p.base, p.tab_active],
                    4.5,
                    true,
                );
            }
            p
        };
        cache.set(Some((theme, value)));
        value
    })
}
fn preset_bar(theme: Theme) -> BarPalette {
    match theme {
        Theme::Minamo => BarPalette {
            base: 0x161b22,
            tab_active: 0x24353c,
            accent: 0x76dacc,
            text: 0xeaf1f5,
            muted: 0x88919c,
        },
        Theme::Yunagi => BarPalette {
            base: 0x101117,
            tab_active: 0x282937,
            accent: 0xb7b9df,
            text: 0xe5e6ed,
            muted: 0x9295aa,
        },
    }
}

#[test]
fn accent_only_keeps_native_surfaces_and_remains_readable() {
    let mut a = Appearance::default();
    let base = bar_palette(a);
    a.colors.accent = Some(Rgb::from_rgb(base.base));
    let colors = bar_palette(a);
    assert_eq!(base.base, colors.base);
    for surface in [colors.base, colors.tab_active] {
        assert!(nsh_ui_palette::operator::oklch::ratio(colors.accent, surface) >= 4.5);
    }
    a.colors.background = Some(Rgb::from_rgb(0x7d3219));
    assert_eq!(bar_palette(a).base, panel_colors(a, true).background);
    assert_eq!(bar_palette(Default::default()), base);
}

/// Per-widget overrides shared by the live bar and the editor sample, in RGB.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetSkin {
    pub gap: i32,
    pub radius: i32,
    pub foreground: Option<u32>,
    pub background: Option<u32>,
}
impl WidgetSkin {
    pub fn new(c: &Config, w: lattide_config::Widget, h: i32) -> Self {
        let Some(s) = c.widget_styles.get(&w) else {
            return Self::default();
        };
        let scale = |n: u8| (i32::from(n) * h + 18) / 36;
        let rgb = |v: &str| u32::from_str_radix(v.strip_prefix('#')?, 16).ok();
        Self {
            gap: scale(s.gap),
            radius: scale(s.radius),
            foreground: s.foreground.as_deref().and_then(rgb),
            background: s.background.as_deref().and_then(rgb),
        }
    }
}
pub fn focus_label(s: &Snapshot, config: Option<&Config>) -> String {
    let Some(exe) = &s.exe else {
        return "当前工作区暂无平铺窗口".into();
    };
    let Some(c) = config else { return exe.clone() };
    let group = c.group(exe).map_or("未分组", |g| &g.name);
    let Some(e) = &s.effects else {
        return exe.clone();
    };
    let state = if s.paused {
        "已暂停".into()
    } else if e.enabled {
        format!("聚焦 {}% · 失焦 {}%", e.active, e.inactive)
    } else {
        "效果已禁用".into()
    };
    format!("{exe} · {group} · {state}")
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    path: PathBuf,
}
impl Entry {
    pub fn icon_rgba(&self) -> Option<Vec<u8>> {
        #[cfg(windows)]
        {
            icon::read(&self.path)
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
    #[cfg(windows)]
    pub fn open(&self) -> Result<(), String> {
        use std::{
            os::windows::ffi::OsStrExt,
            ptr::{null, null_mut},
        };
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let path: Vec<_> = self.path.as_os_str().encode_wide().chain([0]).collect();
        let result = unsafe {
            ShellExecuteW(
                null_mut(),
                null(),
                path.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        } as isize;
        if result <= 32 {
            return Err(format!("无法打开 {} ({result})", self.name));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    pub fn open(&self) -> Result<(), String> {
        Err(format!("仅 Windows 支持 {}", self.path.display()))
    }
}
fn scan(root: &Path, entries: &mut Vec<Entry>, depth: u8) {
    if depth == 0 {
        return;
    }
    let Ok(dir) = root.read_dir() else { return };
    for item in dir.flatten() {
        let Ok(kind) = item.file_type() else { continue };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if item
                .metadata()
                .map_or(true, |m| m.file_attributes() & 0x400 != 0)
            {
                continue;
            }
        }
        let path = item.path();
        if kind.is_dir() {
            scan(&path, entries, depth - 1)
        } else if kind.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && let Some(stem) = path.file_stem()
        {
            entries.push(Entry {
                name: stem.to_string_lossy().into_owned(),
                path,
            })
        }
    }
}
pub fn preview_icons() -> [Option<Vec<u8>>; 3] {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from);
        ["notepad.exe", "calc.exe", "cmd.exe"]
            .map(|exe| icon::read(&root.as_ref()?.join("System32").join(exe)))
    }
    #[cfg(not(windows))]
    {
        [None, None, None]
    }
}
pub fn programs() -> Vec<Entry> {
    let mut entries = Vec::new();
    for dir in ["APPDATA", "PROGRAMDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
    {
        scan(
            &PathBuf::from(dir)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
            &mut entries,
            12,
        );
    }
    entries.sort_by_cached_key(|e| e.name.to_lowercase());
    entries.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    entries
}
pub fn search(entries: &[Entry], q: &str) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    let mut matches: Vec<_> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.name.to_lowercase().find(&q).map(|pos| (pos, i)))
        .collect();
    matches.sort_unstable();
    matches.into_iter().map(|(_, i)| i).collect()
}
#[test]
fn search_links() {
    let dir = tempfile::tempdir().unwrap();
    for file in ["OneNote.lnk", "Note.LNK", "Notes.exe"] {
        std::fs::write(dir.path().join(file), "").unwrap()
    }
    let mut entries = vec![];
    scan(dir.path(), &mut entries, 2);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[search(&entries, " NOTE ")[0]].name, "Note");
}
