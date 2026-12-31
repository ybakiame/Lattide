use super::{
    native::{Scan, Target},
    *,
};
use std::ptr::{null, null_mut};
use windows::{
    Devices::{
        Bluetooth::{BluetoothDevice, BluetoothLEDevice},
        Enumeration::{DeviceInformation, DeviceInformationKind},
        Radios::{Radio, RadioKind, RadioState},
    },
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    core::{HSTRING, Interface, Result},
};
use windows_sys::{
    Win32::{Foundation::HANDLE, NetworkManagement::WiFi::*},
    core::GUID,
};

pub(super) fn bluetooth(scan: &mut Scan) -> Result<()> {
    let radios = Radio::GetRadiosAsync()?.join()?;
    for i in 0..radios.Size()? {
        let radio = radios.GetAt(i)?;
        if radio.Kind()? != RadioKind::Bluetooth {
            continue;
        }
        let mut row = Device::new(Kind::Radio, radio.Name()?.to_string());
        row.active = match radio.State()? {
            RadioState::Unknown => None,
            s => Some(s == RadioState::On),
        };
        scan.add(format!("radio/{i}/{}", row.name), row, None);
    }
    let connected = HSTRING::from("System.Devices.Aep.IsConnected");
    let props: windows_collections::IIterable<HSTRING> = vec![connected.clone()].into();
    for selector in [
        BluetoothDevice::GetDeviceSelectorFromPairingState(true),
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
    ] {
        let devices = selector.and_then(|query| {
            DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
                &query,
                &props,
                DeviceInformationKind::AssociationEndpoint,
            )?
            .join()
        });
        let Ok(devices) = devices else {
            scan.partial();
            continue;
        };
        for i in 0..devices.Size()? {
            let d = devices.GetAt(i)?;
            let mut row = Device::new(Kind::Bluetooth, d.Name()?.to_string());
            row.active = d
                .Properties()?
                .Lookup(&connected)
                .and_then(|v| {
                    v.cast::<windows::Foundation::IPropertyValue>()?
                        .GetBoolean()
                })
                .ok();
            if row.name.is_empty() {
                row.name = "蓝牙设备".into()
            }
            scan.add(d.Id()?.to_string(), row, None);
        }
    }
    Ok(())
}

pub(super) fn network(scan: &mut Scan) -> Result<()> {
    if profiles(scan).is_err() {
        scan.partial()
    }
    if !wifi(scan) {
        scan.partial()
    }
    Ok(())
}
fn profiles(scan: &mut Scan) -> Result<()> {
    let default = NetworkInformation::GetInternetConnectionProfile()
        .and_then(|p| p.NetworkAdapter()?.NetworkAdapterId())
        .ok();
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    for i in 0..profiles.Size()? {
        let profile = profiles.GetAt(i)?;
        let Ok(id) = profile.NetworkAdapter().and_then(|a| a.NetworkAdapterId()) else {
            continue;
        };
        let level = profile.GetNetworkConnectivityLevel()?;
        if level == NetworkConnectivityLevel::None {
            continue;
        }
        let mut row = Device::new(Kind::Profile, profile.ProfileName()?.to_string());
        row.primary = Some(id) == default;
        row.active = Some(level == NetworkConnectivityLevel::InternetAccess);
        scan.add(format!("profile/{id:?}/{}", row.name), row, None);
    }
    Ok(())
}

// Only saved profiles. Never load keys or accept a network name from a widget.
struct Wlan(HANDLE);
impl Wlan {
    fn open() -> Option<Self> {
        let mut handle = null_mut();
        let mut version = 0;
        (unsafe { WlanOpenHandle(2, null(), &mut version, &mut handle) } == 0).then(|| Self(handle))
    }
    fn connected(&self, adapter: &GUID) -> Option<String> {
        let mut bytes = 0;
        let mut data = null_mut();
        unsafe {
            if WlanQueryInterface(
                self.0,
                adapter,
                wlan_intf_opcode_current_connection,
                null(),
                &mut bytes,
                &mut data,
                null_mut(),
            ) != 0
            {
                return None;
            }
            let data = Owned(data.cast::<WLAN_CONNECTION_ATTRIBUTES>());
            if (bytes as usize) < size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                return None;
            }
            Some(name(&(*data.0).strProfileName))
        }
    }
    fn state(&self, adapter: &GUID) -> Option<String> {
        let mut raw = null_mut();
        unsafe {
            if WlanEnumInterfaces(self.0, null(), &mut raw) != 0 {
                return None;
            }
            let list = Owned(raw);
            let info = interfaces(&list)
                .iter()
                .find(|info| guid(&info.InterfaceGuid) == guid(adapter))?;
            if info.isState == wlan_interface_state_disconnected {
                Some(String::new())
            } else if info.isState == wlan_interface_state_connected {
                self.connected(adapter)
            } else {
                None
            }
        }
    }
}
impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, null());
        }
    }
}
struct Owned<T>(*mut T);
impl<T> Drop for Owned<T> {
    fn drop(&mut self) {
        unsafe {
            WlanFreeMemory(self.0.cast());
        }
    }
}
fn name(raw: &[u16]) -> String {
    String::from_utf16_lossy(raw.split(|c| *c == 0).next().unwrap_or_default())
}
fn guid(g: &GUID) -> (u32, u16, u16, [u8; 8]) {
    (g.data1, g.data2, g.data3, g.data4)
}
fn interfaces(list: &Owned<WLAN_INTERFACE_INFO_LIST>) -> &[WLAN_INTERFACE_INFO] {
    unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*list.0).InterfaceInfo).cast(),
            (*list.0).dwNumberOfItems as usize,
        )
    }
}
pub(super) struct Profile {
    adapter: GUID,
    name: String,
    previous: String,
}
impl Profile {
    pub fn apply(&self, cmd: Command) -> Outcome {
        let Some(client) = Wlan::open() else {
            return Outcome::Failed;
        };
        if client.state(&self.adapter).as_ref() != Some(&self.previous) {
            return Outcome::Stale;
        }
        let (result, expected) = unsafe {
            match cmd {
                Command::Connect(_) => {
                    let profile: Vec<u16> = self.name.encode_utf16().chain([0]).collect();
                    let params = WLAN_CONNECTION_PARAMETERS {
                        wlanConnectionMode: wlan_connection_mode_profile,
                        strProfile: profile.as_ptr(),
                        dot11BssType: dot11_BSS_type_any,
                        ..Default::default()
                    };
                    (
                        WlanConnect(client.0, &self.adapter, &params, null()),
                        self.name.as_str(),
                    )
                }
                Command::Disconnect(_) if self.previous == self.name => {
                    (WlanDisconnect(client.0, &self.adapter, null()), "")
                }
                _ => return Outcome::Stale,
            }
        };
        if result != 0 {
            return Outcome::Failed;
        }
        confirm_profile(
            expected,
            (0..30).map(|_| {
                std::thread::sleep(Duration::from_millis(200));
                client.state(&self.adapter)
            }),
        )
    }
}
fn confirm_profile(expected: &str, mut readings: impl Iterator<Item = Option<String>>) -> Outcome {
    if readings.any(|s| s.as_deref() == Some(expected)) {
        Outcome::Applied
    } else {
        Outcome::Failed
    }
}

fn profile_key(adapter: &GUID, previous: &Option<String>, profile: &str) -> String {
    format!("wifi/{:?}/{previous:?}/{profile:?}", guid(adapter))
}

fn wifi(scan: &mut Scan) -> bool {
    let Some(client) = Wlan::open() else {
        return false;
    };
    let mut raw = null_mut();
    unsafe {
        if WlanEnumInterfaces(client.0, null(), &mut raw) != 0 {
            return false;
        }
        let list = Owned(raw);
        for (index, info) in interfaces(&list).iter().enumerate() {
            let adapter = info.InterfaceGuid;
            let previous = client.state(&adapter);
            if previous.is_none() {
                scan.partial()
            }
            let mut ptr = null_mut();
            if WlanGetProfileList(client.0, &adapter, null(), &mut ptr) != 0 {
                scan.partial();
                continue;
            }
            let profiles = Owned(ptr);
            let rows = std::slice::from_raw_parts(
                std::ptr::addr_of!((*profiles.0).ProfileInfo).cast::<WLAN_PROFILE_INFO>(),
                (*profiles.0).dwNumberOfItems as usize,
            );
            for r in rows {
                let profile = name(&r.strProfileName);
                let label = if interfaces(&list).len() > 1 {
                    format!("Wi-Fi {} · {profile}", index + 1)
                } else {
                    profile.clone()
                };
                let mut row = Device::new(Kind::Wifi, label);
                row.active = previous.as_ref().map(|p| p == &profile);
                let key = profile_key(&adapter, &previous, &profile);
                let target = previous.clone().map(|previous| {
                    Target::Wifi(Profile {
                        adapter,
                        name: profile,
                        previous,
                    })
                });
                scan.add(key, row, target);
            }
        }
    }
    true
}

#[test]
fn same_profile_on_two_adapters_and_unconfirmed_network_changes() {
    let first = GUID::from_u128(1);
    let second = GUID::from_u128(2);
    let previous = Some("A".to_owned());
    let key = profile_key(&first, &previous, "B");
    assert_ne!(key, profile_key(&second, &previous, "B"));
    assert_ne!(key, profile_key(&first, &None, "B"));
    assert_ne!(key, profile_key(&first, &Some("C".to_owned()), "B"));
    let readings = || {
        [
            None,
            Some("A".to_string()),
            Some(String::new()),
            None,
            Some("B".to_string()),
        ]
        .into_iter()
    };
    assert_eq!(confirm_profile("", readings()), Outcome::Applied);
    assert_eq!(confirm_profile("B", readings()), Outcome::Applied);
    assert_eq!(confirm_profile("C", readings()), Outcome::Failed);
    assert_eq!(
        confirm_profile("", [None, None].into_iter()),
        Outcome::Failed
    );
}
