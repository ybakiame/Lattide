//! Manager discovery and shortcut status, independent of the visible bar.
use nhwm_config::shortcuts::Chord;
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
    Err("NHWM 未运行".into())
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
        }
    }
    pub fn decode(code: usize) -> Option<Self> {
        Some(match code {
            1..=9 => Self::Workspace((code - 1) as u8),
            301 => Self::Launcher,
            302 => Self::Center,
            303 => Self::Settings,
            304 => Self::Shortcuts,
            305 => Self::ToggleEffects,
            306 => Self::Width,
            _ => return None,
        })
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub current: usize,
    pub paused: bool,
    pub warning: bool,
    pub exe: Option<String>,
}
#[cfg(not(windows))]
pub fn snapshot() -> Option<Snapshot> {
    None
}
#[cfg(not(windows))]
pub fn send(_: Command) -> Result<(), String> {
    Err("NHWM 未运行".into())
}

#[test]
fn protocol() {
    for code in 0..=512 {
        assert_eq!(
            Command::decode(code).map(Command::code),
            matches!(code,1..=9|301..=306).then_some(code)
        );
    }
}
