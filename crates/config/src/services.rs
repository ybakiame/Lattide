//! Public service data. Keys refer to live rows, never to system handles or persisted device IDs.
use crate::WidgetPermission as Permission;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Domain {
    Audio,
    Network,
    Bluetooth,
    Power,
}

impl Domain {
    pub const ALL: [Self; 4] = [Self::Audio, Self::Network, Self::Bluetooth, Self::Power];
    pub fn permission(self) -> Permission {
        match self {
            Self::Audio => Permission::Audio,
            Self::Network => Permission::Network,
            Self::Bluetooth => Permission::Bluetooth,
            Self::Power => Permission::Power,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Output,
    Session,
    Profile,
    Wifi,
    Bluetooth,
    Radio,
    Battery,
    Mains,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: u32,
    pub kind: Kind,
    pub name: String,
    pub output: Option<u32>,
    pub primary: bool,
    pub active: Option<bool>,
    pub level: Option<u8>,
    pub muted: Option<bool>,
    pub charging: Option<bool>,
    pub remaining_minutes: Option<u32>,
}
impl Device {
    pub fn new(kind: Kind, name: impl AsRef<str>) -> Self {
        Self {
            id: 0,
            kind,
            name: name
                .as_ref()
                .chars()
                .filter(|c| !c.is_control())
                .take(96)
                .collect(),
            output: None,
            primary: false,
            active: None,
            level: None,
            muted: None,
            charging: None,
            remaining_minutes: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Loading,
    Ready,
    Partial,
    Unavailable,
    Stale,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub domain: Domain,
    pub status: Status,
    pub items: Vec<Device>,
}
/// Keep the script snapshot bounded. A native list uses a separate, local
/// client and need not materialize its model in the script transport.
pub const SCRIPT_ROWS: usize = 64;
impl Snapshot {
    pub fn for_script(&self) -> Self {
        let truncated = self.items.len() > SCRIPT_ROWS;
        Self {
            domain: self.domain,
            status: if truncated && self.status == Status::Ready {
                Status::Partial
            } else {
                self.status
            },
            items: self.items.iter().take(SCRIPT_ROWS).cloned().collect(),
        }
    }

    pub fn empty(domain: Domain, status: Status) -> Self {
        Self {
            domain,
            status,
            items: vec![],
        }
    }
    pub fn supports(&self, cmd: Command) -> bool {
        if self.domain != cmd.domain() {
            return false;
        }
        if matches!(
            cmd,
            Command::BluetoothSettings | Command::NetworkSettings | Command::SoundSettings
        ) {
            return true;
        }
        if !matches!(self.status, Status::Ready | Status::Partial) {
            return false;
        }
        self.items.iter().any(|r| {
            r.id != 0
                && match cmd {
                    Command::Output(id) => r.id == id && r.kind == Kind::Output && !r.primary,
                    Command::Level(id, n) => {
                        r.id == id
                            && n <= 100
                            && r.level.is_some()
                            && matches!(r.kind, Kind::Output | Kind::Session)
                    }
                    Command::Mute(id, _) => {
                        r.id == id
                            && r.muted.is_some()
                            && matches!(r.kind, Kind::Output | Kind::Session)
                    }
                    Command::Connect(id) => {
                        r.id == id && r.kind == Kind::Wifi && r.active == Some(false)
                    }
                    Command::Disconnect(id) => {
                        r.id == id && r.kind == Kind::Wifi && r.active == Some(true)
                    }
                    _ => false,
                }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Command {
    Output(u32),
    Level(u32, u8),
    Mute(u32, bool),
    Connect(u32),
    Disconnect(u32),
    BluetoothSettings,
    NetworkSettings,
    SoundSettings,
}
impl Command {
    pub fn domain(self) -> Domain {
        match self {
            Self::Connect(_) | Self::Disconnect(_) | Self::NetworkSettings => Domain::Network,
            Self::BluetoothSettings => Domain::Bluetooth,
            _ => Domain::Audio,
        }
    }
    pub fn allowed(self, p: &[Permission]) -> bool {
        p.contains(&self.domain().permission())
            && p.contains(&match self.domain() {
                Domain::Audio => Permission::AudioControl,
                Domain::Network => Permission::NetworkControl,
                Domain::Bluetooth => Permission::BluetoothControl,
                Domain::Power => return false,
            })
    }
    pub fn percent(self) -> Option<u8> {
        if let Self::Level(_, n) = self {
            Some(n)
        } else {
            None
        }
    }
    pub fn target(self) -> Option<u32> {
        match self {
            Self::Output(id)
            | Self::Level(id, _)
            | Self::Mute(id, _)
            | Self::Connect(id)
            | Self::Disconnect(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Pending,
    Applied,
    Opened,
    Failed,
    Stale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub command: Command,
    pub outcome: Outcome,
}

pub fn sample() -> Vec<Snapshot> {
    use Kind::*;
    let mut speaker = Device::new(Output, "扬声器");
    speaker.id = 1;
    speaker.level = Some(50);
    speaker.muted = Some(false);
    speaker.primary = true;
    let mut headphones = speaker.clone();
    headphones.id = 2;
    headphones.primary = false;
    headphones.name = "蓝牙耳机".into();
    let mut app = Device::new(Session, "音乐播放器");
    app.id = 3;
    app.output = Some(1);
    app.level = Some(35);
    app.muted = Some(false);
    app.active = Some(true);
    let mut browser = app.clone();
    browser.name = "浏览器".into();
    browser.level = Some(72);
    browser.id = 4;
    let mut wifi = Device::new(Wifi, "Studio Wi-Fi");
    wifi.id = 5;
    wifi.active = Some(true);
    let mut device = Device::new(Bluetooth, "蓝牙耳机");
    device.id = 6;
    device.active = Some(true);
    let mut battery = Device::new(Battery, "电池");
    battery.id = 7;
    battery.level = Some(68);
    battery.charging = Some(false);
    let mut power = Device::new(Mains, "外接电源");
    power.id = 8;
    power.active = Some(false);
    [
        (Domain::Audio, vec![speaker, headphones, app, browser]),
        (Domain::Network, vec![wifi]),
        (Domain::Bluetooth, vec![device]),
        (Domain::Power, vec![power, battery]),
    ]
    .into_iter()
    .map(|(domain, items)| Snapshot {
        domain,
        items,
        status: Status::Ready,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capabilities_follow_row_state_and_current_grants() {
        use Command::*;
        let mut s = sample();
        let net = &mut s[1];
        assert!(net.supports(Disconnect(5)));
        assert!(!net.supports(Connect(5)));
        assert!(!Disconnect(5).allowed(&[Permission::Network]));
        assert!(!Disconnect(5).allowed(&[Permission::NetworkControl]));
        assert!(Disconnect(5).allowed(&[Permission::Network, Permission::NetworkControl]));
        net.items[0].active = None;
        assert!(!net.supports(Disconnect(5)));
        assert!(!net.supports(Connect(5)));
        net.items[0].active = Some(false);
        assert!(net.supports(Connect(5)));
        net.status = Status::Stale;
        assert!(!net.supports(Connect(5)));
        assert!(net.supports(NetworkSettings));
        assert!(!s[2].supports(Connect(6)));
        assert!(!BluetoothSettings.allowed(&[Permission::Bluetooth]));
        assert!(s[2].supports(BluetoothSettings));
        assert!(!s[3].supports(Level(7, 22)));
        let audio = &mut s[0];
        assert!(!audio.supports(Output(1)));
        assert!(!audio.supports(Level(3, 101)));
        assert!(audio.supports(Mute(3, true)));
        audio.items.retain(|r| r.id != 3);
        assert!(!audio.supports(Mute(3, true)));
        assert!(!audio.supports(Level(3, 22)));
    }
}
