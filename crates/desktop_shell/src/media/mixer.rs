//! Resolve a single render session on the media worker's COM apartment.
//! No endpoint volume object or native identifier reaches the extension.
use super::Manager;
use crate::audio::device_id;
use lattide_config::widget_data::VolumeStatus::{self, Ambiguous, Inactive, Unavailable};
use windows::{
    Win32::{
        Media::Audio::*,
        Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath},
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
    core::{HSTRING, Interface, PWSTR},
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Route {
    pub session: String,
    pub output: String,
    pub active: bool,
    pub is_default: Option<bool>,
}

pub(super) struct Binding {
    pub key: Route,
    volume: ISimpleAudioVolume,
}

impl Binding {
    pub fn read(&self) -> Option<u8> {
        let value = unsafe { self.volume.GetMasterVolume().ok()? };
        (0.0..=1.0)
            .contains(&value)
            .then(|| (value * 100.).round() as u8)
    }
    pub fn set(&self, value: u8) -> bool {
        value <= 100
            && unsafe {
                self.volume
                    .SetMasterVolume(f32::from(value) / 100., std::ptr::null())
                    .is_ok()
            }
    }
}

// Strings returned by the Shell and Core Audio belong to the COM allocator.
pub(crate) unsafe fn take_string(raw: PWSTR) -> Option<String> {
    if raw.is_null() {
        return None;
    }
    unsafe {
        let value = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0.cast()));
        value.filter(|s| !s.is_empty())
    }
}

// Desktop apps can publish an explicit AppUserModelID (e.g. Chrome) that
// GetApplicationUserModelId on the audio process doesn't know about.
fn shell_target(source: &str) -> Option<String> {
    if source.is_empty()
        || source.len() > 512
        || source.contains(['\0', ':', '/'])
        || source
            .split('\\')
            .any(|part| matches!(part, "" | "." | ".."))
        || (!source.contains('\\') && source.to_ascii_lowercase().ends_with(".exe"))
    {
        return None;
    }
    let name = HSTRING::from(format!(r"shell:AppsFolder\{source}"));
    unsafe {
        let app: IShellItem2 = SHCreateItemFromParsingName(&name, None).ok()?;
        let id = take_string(app.GetString(&PKEY_AppUserModel_ID).ok()?)?;
        if !id.eq_ignore_ascii_case(source) {
            return None;
        }
        take_string(app.GetString(&PKEY_Link_TargetParsingPath).ok()?)
            .filter(|path| std::path::Path::new(path).is_absolute())
    }
}

fn matches_process(source: &str, target: Option<&str>, pid: u32) -> bool {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut app = [0u16; 256];
        let mut size = app.len() as u32;
        let identified =
            GetApplicationUserModelId(process, &mut size, app.as_mut_ptr()) == 0 && size > 1;
        let mut path = [0u16; 4096];
        let mut len = path.len() as u32;
        let has_path = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        if identified
            && String::from_utf16(&app[..size as usize - 1])
                .is_ok_and(|id| id.eq_ignore_ascii_case(source))
        {
            return true;
        }
        has_path
            && String::from_utf16(&path[..len as usize])
                .is_ok_and(|path| matches_image(source, target, &path))
    }
}

fn matches_image(source: &str, target: Option<&str>, path: &str) -> bool {
    if let Some(target) = target {
        return path.eq_ignore_ascii_case(target);
    }
    path.eq_ignore_ascii_case(source)
        || path
            .rsplit_once('\\')
            .is_some_and(|(_, exe)| exe.eq_ignore_ascii_case(source))
}

// GetCurrentSession and GetSessions can return different COM wrappers for
// the same player. Count the source IDs instead of comparing wrapper pointers.
fn unique_source(
    source: &str,
    sessions: impl IntoIterator<Item = windows::core::Result<HSTRING>>,
) -> Result<(), VolumeStatus> {
    let mut found = false;
    for id in sessions {
        if id
            .map_err(|_| Unavailable)?
            .to_string()
            .eq_ignore_ascii_case(source)
        {
            if found {
                return Err(Ambiguous);
            }
            found = true;
        }
    }
    found.then_some(()).ok_or(Unavailable)
}

pub(super) fn resolve(
    manager: &Manager,
    source: &HSTRING,
    paused: bool,
) -> Result<Binding, VolumeStatus> {
    if source.is_empty() {
        return Err(Unavailable);
    }
    let sessions = manager.GetSessions().map_err(|_| Unavailable)?;
    let count = sessions.Size().map_err(|_| Unavailable)?;
    let source = source.to_string();
    unique_source(
        &source,
        (0..count).map(|i| sessions.GetAt(i)?.SourceAppUserModelId()),
    )?;
    lookup(&source, paused)
}

fn lookup(source: &str, paused: bool) -> Result<Binding, VolumeStatus> {
    let target = shell_target(source);
    let mut found = None;
    let mut dormant = None;
    let mut inactive_count = 0;
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|_| Unavailable)?;
        let default = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .and_then(|d| device_id(&d))
            .ok();
        let outputs = devices
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|_| Unavailable)?;
        for i in 0..outputs.GetCount().map_err(|_| Unavailable)? {
            let device = outputs.Item(i).map_err(|_| Unavailable)?;
            let mgr: IAudioSessionManager2 =
                device.Activate(CLSCTX_ALL, None).map_err(|_| Unavailable)?;
            let sessions = mgr.GetSessionEnumerator().map_err(|_| Unavailable)?;
            for j in 0..sessions.GetCount().map_err(|_| Unavailable)? {
                let session: IAudioSessionControl2 = sessions
                    .GetSession(j)
                    .map_err(|_| Unavailable)?
                    .cast()
                    .map_err(|_| Unavailable)?;
                let state = session.GetState().map_err(|_| Unavailable)?;
                if state == AudioSessionStateExpired || session.IsSystemSoundsSession().0 == 0 {
                    continue;
                }
                // GetProcessId may succeed with AUDCLNT_S_NO_SINGLE_PROCESS.
                // The generated wrapper discards that distinction.
                let mut pid = 0;
                let status = (session.vtable().GetProcessId)(session.as_raw(), &mut pid);
                if status.is_err() || pid == 0 || !matches_process(source, target.as_deref(), pid) {
                    continue;
                }
                let active = state == AudioSessionStateActive;
                if !active {
                    // MediaPlayer may keep a dormant cross-process session
                    // alongside the app's own stream. Never bind to that stub.
                    if status.0 != 0 {
                        continue;
                    }
                    inactive_count += 1;
                    if !paused || inactive_count > 1 {
                        continue;
                    }
                } else if status.0 != 0 || found.is_some() {
                    return Err(Ambiguous);
                }
                let raw = session
                    .GetSessionInstanceIdentifier()
                    .map_err(|_| Unavailable)?;
                let key = take_string(raw).ok_or(Unavailable)?;
                let output = device_id(&device).map_err(|_| Unavailable)?;
                let binding = Binding {
                    key: Route {
                        session: key,
                        active,
                        is_default: default.as_ref().map(|id| id == &output),
                        output,
                    },
                    volume: session.cast().map_err(|_| Unavailable)?,
                };
                if active {
                    found = Some(binding);
                } else {
                    dormant = Some(binding);
                }
            }
        }
    }
    match (found, inactive_count, dormant) {
        (Some(binding), _, _) | (None, 1, Some(binding)) => Ok(binding),
        (_, 0, _) => Err(Unavailable),
        _ if paused => Err(Ambiguous),
        _ => Err(Inactive),
    }
}

#[test]
fn exact_application_names_only() {
    let image = r"C:\Player\Music.exe";
    assert!(matches_image("music.exe", None, image));
    assert!(matches_image(image, None, image));
    assert!(!matches_image("Music", None, image));
    assert!(!matches_image("usic.exe", None, image));
    assert!(!matches_image(r"D:\Player\Music.exe", None, image));
}

#[test]
fn registered_paths_and_unique_sources() {
    let image = r"C:\Browser\chrome.exe";
    assert!(matches_image("Chrome", Some(image), image));
    assert!(!matches_image(
        "Chrome",
        Some(image),
        r"D:\Other\chrome.exe"
    ));
    let id = || Ok(HSTRING::from("CLOUDMUSIC.exe"));
    assert_eq!(unique_source("cloudmusic.exe", [id()]), Ok(()));
    assert_eq!(unique_source("Chrome", [id()]), Err(Unavailable));
    assert_eq!(
        unique_source("cloudmusic.exe", [id(), id()]),
        Err(Ambiguous)
    );
}
