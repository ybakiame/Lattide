//! Manager discovery and shortcut status, independent of the visible bar.
pub mod build;
pub mod reader;
mod snapshot_file;
pub mod widget;
use lattide_config::shortcuts::Chord;
use std::collections::BTreeMap;
pub type Active = BTreeMap<usize, Chord>;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;
#[cfg(not(windows))]
pub fn status() -> Option<Active> {
    None
}
#[cfg(not(windows))]
pub fn quit() -> Result<(), String> {
    Err("Lattide 未运行".into())
}
#[cfg(not(windows))]
pub fn available(_: Chord) -> bool {
    true
}

/// Stable message codes, independent of registration slots and keyboard layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Workspace(u8),
    Launcher,
    Center,
    Settings,
    Shortcuts,
    ToggleEffects,
    Width,
    SetWidth(u8),
    Overview,
    Display(DisplayAction),
}

/// Device digest, independent of enumeration order. Zero is reserved for a
/// missing property in the native command and snapshot transports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DisplayId(std::num::NonZeroU64);

impl DisplayId {
    pub fn new(value: u64) -> Option<Self> {
        std::num::NonZeroU64::new(value).map(Self)
    }

    pub fn value(self) -> u64 {
        self.0.get()
    }

    pub fn parse(s: &str) -> Option<Self> {
        if s.len() != 16 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Self::new(u64::from_str_radix(s, 16).ok()?)
    }
}

impl std::fmt::Display for DisplayId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:016x}", self.value())
    }
}

impl serde::Serialize for DisplayId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayAction {
    FocusPrevious,
    FocusNext,
    MovePrevious,
    MoveNext,
    Focus(DisplayId),
    Move(DisplayId),
}
impl Command {
    pub fn code(self) -> usize {
        match self {
            Self::Workspace(n) => n as usize + 1,
            Self::Launcher => 301,
            Self::Center => 302,
            Self::Settings => 303,
            Self::Shortcuts => 304,
            Self::ToggleEffects => 305,
            Self::Width => 306,
            Self::SetWidth(percent) => 400 + usize::from(percent),
            Self::Overview => 307,
            Self::Display(DisplayAction::FocusPrevious) => 308,
            Self::Display(DisplayAction::FocusNext) => 309,
            Self::Display(DisplayAction::MovePrevious) => 310,
            Self::Display(DisplayAction::MoveNext) => 311,
            Self::Display(DisplayAction::Focus(_)) => 312,
            Self::Display(DisplayAction::Move(_)) => 313,
        }
    }
    pub fn target(self) -> Option<DisplayId> {
        match self {
            Self::Display(DisplayAction::Focus(id) | DisplayAction::Move(id)) => Some(id),
            _ => None,
        }
    }

    pub fn decode(code: usize, target: Option<DisplayId>) -> Option<Self> {
        if let Some(id) = target {
            return match code {
                312 => Some(Self::Display(DisplayAction::Focus(id))),
                313 => Some(Self::Display(DisplayAction::Move(id))),
                _ => None,
            };
        }
        Some(match code {
            1..=9 => Self::Workspace((code - 1) as u8),
            301 => Self::Launcher,
            302 => Self::Center,
            303 => Self::Settings,
            304 => Self::Shortcuts,
            305 => Self::ToggleEffects,
            306 => Self::Width,
            307 => Self::Overview,
            420..=500 => Self::SetWidth((code - 400) as u8),
            308 => Self::Display(DisplayAction::FocusPrevious),
            309 => Self::Display(DisplayAction::FocusNext),
            310 => Self::Display(DisplayAction::MovePrevious),
            311 => Self::Display(DisplayAction::MoveNext),
            _ => return None,
        })
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct FocusEffects {
    pub enabled: bool,
    pub active: u8,
    pub inactive: u8,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub widget_hosts: Vec<(lattide_config::BuildSource, build::Diagnostics)>,
    pub build: build::Diagnostics,
    pub build_source: Option<lattide_config::BuildSource>,
    pub current: usize,
    pub paused: bool,
    pub warning: bool,
    pub exe: Option<String>,
    pub effects: Option<FocusEffects>,
}
#[cfg(not(windows))]
pub fn snapshot() -> Option<Snapshot> {
    None
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(isize)]
pub enum Outcome {
    Accepted = 1,
    Applied,
    Unchanged,
    Rejected,
}

#[cfg(not(windows))]
pub struct Receipt;
#[cfg(not(windows))]
impl Receipt {
    pub fn poll(&self) -> Result<Option<Outcome>, String> {
        Err("Lattide 未运行".into())
    }
    pub fn wait(&self) -> Result<Outcome, String> {
        Err("Lattide 未运行".into())
    }
}
#[cfg(not(windows))]
pub fn send(_: Command) -> Result<Receipt, String> {
    Err("Lattide 未运行".into())
}

#[test]
fn protocol() {
    assert_eq!(Command::Width.code(), 306);
    let id = DisplayId::new(u64::MAX).unwrap();
    for action in [DisplayAction::Focus(id), DisplayAction::Move(id)] {
        let cmd = Command::Display(action);
        assert_eq!(Command::decode(cmd.code(), cmd.target()), Some(cmd));
        assert_eq!(Command::decode(cmd.code(), None), None);
    }
    assert_eq!(Command::decode(310, Some(id)), None);
    for n in 0..=u8::MAX {
        let cmd = Command::SetWidth(n);
        assert_eq!(
            Command::decode(cmd.code(), cmd.target()),
            (20..=100).contains(&n).then_some(cmd)
        );
    }
    for code in 0..=512 {
        assert_eq!(
            Command::decode(code, None).map(Command::code),
            matches!(code,1..=9|301..=311|420..=500).then_some(code)
        );
    }
}

/// Numeric snapshot metadata. Window titles are queried locally by the shell.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Entry {
    pub id: usize,
    /// Manager-local attachment identity. Reattaching a reused HWND changes it.
    pub instance: usize,
    pub workspace: usize,
    pub column: usize,
    pub row: usize,
    /// Number of windows in this column. Detached windows have no column.
    pub rows: usize,
    /// The selected row belongs to the column, independently of foreground focus.
    pub selected: bool,
    pub tabbed: bool,
    pub floating: bool,
    pub active: bool,
    pub expanded: bool,
    pub minimized: bool,
    pub width: u8,
}
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layout {
    pub current: usize,
    pub paused: bool,
    pub warning: bool,
    pub windows: Vec<Entry>,
}
impl Layout {
    pub fn counts(&self) -> [usize; 9] {
        let mut counts = [0; 9];
        for w in &self.windows {
            counts[w.workspace] += 1;
        }
        counts
    }
}
/// One coherent publication, in the same order as the display list.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DesktopLayout {
    pub active: usize,
    pub displays: Vec<DisplayLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisplayLayout {
    pub id: DisplayId,
    /// Native owner of this output's panels, absent when the bar is hidden.
    pub bar: Option<usize>,
    pub layout: Layout,
}

#[cfg(not(windows))]
pub fn desktop_layout() -> Option<DesktopLayout> {
    None
}
#[cfg(not(windows))]
pub fn layout() -> Option<Layout> {
    None
}
#[cfg(not(windows))]
pub fn window_executable(_: usize) -> Option<String> {
    None
}
#[cfg(not(windows))]
pub fn window_label(_: usize) -> String {
    String::new()
}
#[cfg(not(windows))]
pub struct LayoutSubscription;
#[cfg(not(windows))]
pub struct Activation;
#[cfg(not(windows))]
impl LayoutSubscription {
    pub fn connect() -> Result<Self, String> {
        Err("管理器未运行".into())
    }
    pub fn poll(&mut self) -> Result<Option<DesktopLayout>, String> {
        Err("管理器未运行".into())
    }
    pub fn activate(&self, _: usize, _: usize) -> Result<Activation, String> {
        Err("管理器未运行".into())
    }
}
#[cfg(not(windows))]
impl Activation {
    pub fn finished(&self, _: &DesktopLayout) -> Result<bool, String> {
        Err("管理器未运行".into())
    }
}
