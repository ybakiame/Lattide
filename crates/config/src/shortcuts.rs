//! Logical action IDs are stable across key rebinding. The numeric values match
//! the original manager's action dispatch and don't specify physical keys.
use std::collections::BTreeMap;
pub type Overrides = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chord {
    pub mods: u32,
    pub vk: u32,
}
const KEYS: &[(&str, u32)] = &[
    ("Space", 32),
    ("Tab", 9),
    ("Enter", 13),
    ("Left", 37),
    ("Up", 38),
    ("Right", 39),
    ("Down", 40),
    ("Home", 36),
    ("End", 35),
    ("PageUp", 33),
    ("PageDown", 34),
    ("Delete", 46),
    ("Insert", 45),
    (",", 188),
    (".", 190),
    ("/", 191),
    (";", 186),
    ("[", 219),
    ("]", 221),
    ("-", 189),
    ("=", 187),
    ("\\", 220),
    ("'", 222),
    ("`", 192),
];
const MODS: [(&str, u32); 4] = [("Ctrl", 2), ("Alt", 1), ("Shift", 4), ("Win", 8)];
impl Chord {
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut parts = s.split('+').map(str::trim);
        let key = parts.next_back().unwrap_or_default().to_ascii_uppercase();
        let mut mods = 0;
        for part in parts {
            let Some(&(_, bit)) = MODS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(part))
            else {
                return Err(format!("未知修饰键 {part}"));
            };
            if mods & bit != 0 {
                return Err(format!("重复修饰键 {part}"));
            }
            mods |= bit;
        }
        if mods & 11 == 0 {
            return Err("请包含 Ctrl、Alt 或 Win".into());
        }
        let vk = if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() {
            key.as_bytes()[0] as u32
        } else if let Some(n) = key
            .strip_prefix('F')
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|n| (1..=24).contains(n))
        {
            111 + n
        } else {
            KEYS.iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&key))
                .map(|(_, vk)| *vk)
                .ok_or_else(|| format!("不支持的按键 {key}"))?
        };
        Ok(Self { mods, vk })
    }
    pub fn parts(self) -> Vec<String> {
        let mut parts: Vec<_> = MODS
            .iter()
            .filter(|(_, bit)| self.mods & bit != 0)
            .map(|(name, _)| name.to_string())
            .collect();
        parts.push(match self.vk {
            112..=135 => format!("F{}", self.vk - 111),
            48..=57 | 65..=90 => (self.vk as u8 as char).to_string(),
            vk => KEYS
                .iter()
                .find(|(_, v)| *v == vk)
                .map_or("?", |(name, _)| name)
                .into(),
        });
        parts
    }
    pub fn label(self) -> String {
        self.parts().join("+")
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub id: usize,
    pub name: String,
    pub title: String,
    pub default: Chord,
    pub requested: Chord,
    pub fallback: Option<Chord>,
}
pub fn catalog() -> Vec<Binding> {
    let mut result = vec![];
    let mut push = |key: u8, shift: bool, name: String, title: String| {
        let vk = match key {
            b',' => 188,
            b'.' => 190,
            b'/' => 191,
            v => v as u32,
        };
        let default = Chord {
            mods: if shift { 7 } else { 3 },
            vk,
        };
        let fallback = match key {
            b'1'..=b'9' => Some(Chord {
                vk: 112 + u32::from(key - b'1'),
                ..default
            }),
            33 | 34 => Some(Chord {
                vk: if key == 33 { 219 } else { 221 },
                ..default
            }),
            b'B' | b'U' | b'T' | b'F' | b'O' => Some(Chord { mods: 7, ..default }),
            b'M' => Some(Chord { vk: 122, ..default }),
            b'C' => Some(Chord { vk: 121, ..default }),
            b'R' => Some(Chord { vk: 87, ..default }),
            _ => None,
        };
        result.push(Binding {
            id: key as usize + if shift { 256 } else { 0 },
            name,
            title,
            default,
            requested: default,
            fallback,
        });
    };
    for (key, name, title) in [
        (b'H', "left", "左列"),
        (b'L', "right", "右列"),
        (b'K', "up", "上方窗口"),
        (b'J', "down", "下方窗口"),
    ] {
        push(key, false, format!("focus_{name}"), format!("聚焦{title}"));
    }
    for (key, name, title) in [
        (b'H', "move_left", "向左移列"),
        (b'L', "move_right", "向右移列"),
        (b'K', "move_up", "上移窗口"),
        (b'J', "move_down", "下移窗口"),
    ] {
        push(key, true, name.into(), title.into());
    }
    for (key, name, title) in [
        (b'R', "width", "切换列宽"),
        (b'M', "maximize", "铺满或还原窗口"),
        (b',', "consume", "合入右侧窗口"),
        (b'.', "expel", "拆分为新列"),
        (b' ', "float", "切换浮动"),
        (b'/', "shortcuts", "快捷键总览"),
        (b'P', "settings", "桌面设置"),
        (13, "launcher", "应用启动器"),
        (b'C', "center", "控制中心"),
        (b'Q', "quit", "退出 Lattide"),
    ] {
        push(key, false, name.into(), title.into());
    }
    push(33, false, "page_left".into(), "向左翻页".into());
    push(34, false, "page_right".into(), "向右翻页".into());
    for moving in [false, true] {
        for n in 1..=9 {
            let (name, title) = if moving {
                ("move_workspace", "移到工作区")
            } else {
                ("workspace", "切到工作区")
            };
            push(
                b'0' + n,
                moving,
                format!("{name}_{n}"),
                format!("{title} {n}"),
            );
        }
    }
    for (key, name, title) in [
        (b'B', "previous_workspace", "返回上个工作区"),
        (b'U', "previous_focus", "返回上个平铺窗口"),
        (b'T', "toggle_tabs", "切换列标签与堆叠"),
        (b'F', "focus_layer", "聚焦浮动或平铺层"),
        (b'O', "overview", "窗口概览"),
    ] {
        push(key, false, name.into(), title.into());
    }
    for (key, direction, title) in [(36, "previous", "上一屏"), (35, "next", "下一屏")] {
        push(
            key,
            false,
            format!("focus_{direction}_display"),
            format!("聚焦{title}"),
        );
        push(
            key,
            true,
            format!("move_{direction}_display"),
            format!("移到{title}"),
        );
    }
    result
}
pub fn resolve(overrides: &Overrides) -> Result<Vec<Binding>, String> {
    let mut list = catalog();
    for (name, key) in overrides {
        let entry = list
            .iter_mut()
            .find(|b| &b.name == name)
            .ok_or_else(|| format!("未知快捷键操作 {name}"))?;
        entry.requested = Chord::parse(key).map_err(|e| format!("{} · {e}", entry.title))?;
        entry.fallback = None;
    }
    let mut seen = BTreeMap::new();
    for b in &list {
        if let Some(other) = seen.insert(b.requested, &b.title) {
            return Err(format!(
                "{} 同时用于「{}」和「{}」",
                b.requested.label(),
                other,
                b.title
            ));
        }
    }
    Ok(list)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_and_overrides() {
        let defaults = resolve(&Overrides::new()).unwrap();
        assert_eq!(defaults.len(), 47);
        let mut ids = std::collections::BTreeSet::new();
        for entry in defaults {
            assert!(ids.insert(entry.id));
            assert_eq!(Chord::parse(&entry.default.label()).unwrap(), entry.default);
        }
        let mut map = Overrides::new();
        for bad in [
            "",
            "X",
            "Shift+A",
            "Ctrl+Ctrl+B",
            "Win+F25",
            "Alt+Z+Y",
            "ctrl+alt+q",
        ] {
            map.insert("width".into(), bad.into());
            assert!(resolve(&map).is_err(), "{bad}");
        }
        map.insert("width".into(), " shift + ctrl+F9 ".into());
        let width = resolve(&map)
            .unwrap()
            .into_iter()
            .find(|e| e.name == "width")
            .unwrap();
        assert_eq!(width.requested.label(), "Ctrl+Shift+F9");
        assert_eq!(width.fallback, None);
        map.insert("bogus".into(), "Alt+X".into());
        assert!(resolve(&map).is_err());
    }
}
