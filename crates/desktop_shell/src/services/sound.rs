use super::{
    native::{Scan, Target},
    *,
};
use crate::{audio::device_id, media::mixer::take_string};
use std::ptr::null;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::{Endpoints::IAudioEndpointVolume, *},
        System::Com::{
            CLSCTX_ALL, CoCreateInstance, STGM_READ, StructuredStorage::PropVariantToStringAlloc,
        },
    },
    core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, Result},
};

// Optional Windows 10/11 policy interface. Its first ten methods after
// IUnknown concern formats, periods and properties. Never use a different
// interface version as a fallback. The system settings action stays available.
#[repr(C)]
struct PolicyVtable {
    base: IUnknown_Vtbl,
    reserved: [usize; 10],
    set_default: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
}
#[derive(Clone)]
#[repr(transparent)]
struct Policy(IUnknown);
unsafe impl Interface for Policy {
    type Vtable = PolicyVtable;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}
fn policy() -> Result<Policy> {
    unsafe {
        CoCreateInstance(
            &GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9),
            None,
            CLSCTX_ALL,
        )
    }
}
fn devices() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn default_id(devices: &IMMDeviceEnumerator, role: ERole) -> Result<String> {
    device_id(&unsafe { devices.GetDefaultAudioEndpoint(eRender, role)? })
}
fn set_role(policy: &Policy, id: &str, role: ERole) -> Result<()> {
    let name = HSTRING::from(id);
    unsafe { (policy.vtable().set_default)(policy.as_raw(), PCWSTR(name.as_ptr()), role).ok() }
}
fn switch(id: &str) -> Result<bool> {
    let policy = policy()?;
    let devices = devices()?;
    let before = [
        (eConsole, default_id(&devices, eConsole)?),
        (eMultimedia, default_id(&devices, eMultimedia)?),
    ];
    for (role, prior) in &before {
        if prior != id && set_role(&policy, id, *role).is_err() {
            break;
        }
    }
    for _ in 0..8 {
        if before
            .iter()
            .all(|(role, _)| default_id(&devices, *role).as_deref() == Ok(id))
        {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    // A partial switch must not leave the two roles split. Never undo a
    // concurrent choice made by another client.
    for (role, prior) in before {
        if prior != id && default_id(&devices, role).as_deref() == Ok(id) {
            let _ = set_role(&policy, &prior, role);
        }
    }
    Ok(false)
}
pub(super) enum Control {
    Output(String, IAudioEndpointVolume),
    Session(ISimpleAudioVolume),
}
fn percent(v: f32) -> u8 {
    (v * 100.).round().clamp(0., 100.) as u8
}
impl Control {
    pub fn apply(&self, cmd: Command) -> Outcome {
        if self.write(cmd).unwrap_or(false) {
            Outcome::Applied
        } else {
            Outcome::Failed
        }
    }
    fn write(&self, cmd: Command) -> Result<bool> {
        unsafe {
            Ok(match (self, cmd) {
                (Self::Output(id, _), Command::Output(_)) => return switch(id),
                (Self::Output(_, v), Command::Level(_, n)) => {
                    v.SetMasterVolumeLevelScalar(n as f32 / 100., null())?;
                    percent(v.GetMasterVolumeLevelScalar()?).abs_diff(n) <= 1
                }
                (Self::Session(v), Command::Level(_, n)) => {
                    v.SetMasterVolume(n as f32 / 100., null())?;
                    percent(v.GetMasterVolume()?) == n
                }
                (Self::Output(_, v), Command::Mute(_, mute)) => {
                    v.SetMute(mute, null())?;
                    v.GetMute()?.as_bool() == mute
                }
                (Self::Session(v), Command::Mute(_, mute)) => {
                    v.SetMute(mute, null())?;
                    v.GetMute()?.as_bool() == mute
                }
                _ => false,
            })
        }
    }
}

fn friendly(device: &IMMDevice) -> Option<String> {
    unsafe {
        let props = device.OpenPropertyStore(STGM_READ).ok()?;
        let value = props.GetValue(&PKEY_Device_FriendlyName).ok()?;
        take_string(PropVariantToStringAlloc(&value).ok()?)
    }
}
fn process_name(pid: u32) -> Option<String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let mut buf = [0u16; 4096];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(p);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(
            std::path::Path::new(&path)
                .file_stem()?
                .to_string_lossy()
                .into_owned(),
        )
    }
}

fn session(scan: &mut Scan, control: IAudioSessionControl2, output: u32) -> Result<()> {
    unsafe {
        let state = control.GetState()?;
        if state == AudioSessionStateExpired {
            return Ok(());
        }
        let system = control.IsSystemSoundsSession().0 == 0;
        let Some(instance) = take_string(control.GetSessionInstanceIdentifier()?) else {
            return Ok(());
        };
        let title = if system {
            "系统声音".into()
        } else {
            control
                .GetProcessId()
                .ok()
                .and_then(process_name)
                .or_else(|| {
                    take_string(control.GetDisplayName().ok()?).filter(|s| !s.starts_with('@'))
                })
                .unwrap_or_else(|| "音频会话".into())
        };
        let v: ISimpleAudioVolume = control.cast()?;
        let mut row = Device::new(Kind::Session, title);
        row.output = Some(output);
        row.active = Some(state == AudioSessionStateActive);
        row.level = Some(percent(v.GetMasterVolume()?));
        row.muted = Some(v.GetMute()?.as_bool());
        scan.add(
            format!("session/{output}/{instance}"),
            row,
            Some(Target::Audio(Control::Session(v))),
        );
        Ok(())
    }
}
fn endpoint(scan: &mut Scan, device: IMMDevice, default: Option<&str>) -> Result<()> {
    unsafe {
        let key = device_id(&device)?;
        let mut row = Device::new(
            Kind::Output,
            friendly(&device).unwrap_or_else(|| "音频输出".into()),
        );
        row.primary = Some(key.as_str()) == default;
        let v: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        row.level = Some(percent(v.GetMasterVolumeLevelScalar()?));
        row.muted = Some(v.GetMute()?.as_bool());
        let output = scan.add(
            format!("endpoint/{default:?}/{key}"),
            row,
            Some(Target::Audio(Control::Output(key, v))),
        );
        let m: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = m.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            if sessions
                .GetSession(i)
                .and_then(|s| s.cast())
                .and_then(|s| session(scan, s, output))
                .is_err()
            {
                scan.partial()
            }
        }
        Ok(())
    }
}
pub(super) fn collect(scan: &mut Scan) -> Result<()> {
    let devices = devices()?;
    let default = default_id(&devices, eMultimedia).ok();
    unsafe {
        let list = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            if list
                .Item(i)
                .and_then(|d| endpoint(scan, d, default.as_deref()))
                .is_err()
            {
                scan.partial()
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(super) fn can_switch() -> bool {
    policy().is_ok()
}

#[test]
#[ignore = "Temporarily changes Windows default render device. Requires explicit opt-in."]
fn switch_and_restore() {
    use windows::Win32::System::WinRT::*;
    if std::env::var("LATTIDE_TEST_OUTPUT_SWITCH").as_deref() != Ok("once") {
        return;
    }
    struct Restore {
        policy: Policy,
        devices: IMMDeviceEnumerator,
        roles: [(ERole, String); 3],
    }
    impl Restore {
        fn matches(&self) -> bool {
            self.roles
                .iter()
                .all(|(r, id)| default_id(&self.devices, *r).as_ref() == Ok(id))
        }
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            for _ in 0..5 {
                if self.matches() {
                    return;
                }
                for (role, id) in &self.roles {
                    if default_id(&self.devices, *role).as_ref() != Ok(id) {
                        let _ = set_role(&self.policy, id, *role);
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).unwrap() }
    {
        let dev = devices().unwrap();
        let roles =
            [eConsole, eMultimedia, eCommunications].map(|r| (r, default_id(&dev, r).unwrap()));
        let outputs = unsafe {
            dev.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .unwrap()
        };
        let target = (0..unsafe { outputs.GetCount().unwrap() })
            .filter_map(|i| device_id(&unsafe { outputs.Item(i).ok()? }).ok())
            .find(|id| !roles.iter().any(|(_, s)| s == id))
            .expect("second output");
        let restore = Restore {
            policy: policy().unwrap(),
            devices: dev.clone(),
            roles: roles.clone(),
        };
        assert!(restore.matches());
        let changed = switch(&target);
        let comm_unchanged = default_id(&dev, eCommunications).as_ref() == Ok(&roles[2].1);
        drop(restore);
        std::thread::sleep(Duration::from_millis(350));
        assert!(
            roles
                .iter()
                .all(|(r, id)| default_id(&dev, *r).as_ref() == Ok(id))
        );
        println!("PASS restored all three original render roles");
        assert_eq!(changed, Ok(true));
        println!(
            "PASS verified console and multimedia switch. Communications unchanged during switch: {comm_unchanged}"
        );
    }
    unsafe { RoUninitialize() }
}
