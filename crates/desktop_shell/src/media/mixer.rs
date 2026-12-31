//! Resolve a single render session on the media worker's COM apartment.
//! No endpoint volume object or native identifier reaches the extension.
use super::{Manager, Session};
use windows::{
    Win32::{
        Media::Audio::*,
        System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree},
    },
    core::{HSTRING, Interface},
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::Packaging::Appx::GetApplicationUserModelId,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
};

pub(super) struct Binding {
    pub key: String,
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

fn matches_process(source: &str, pid: u32) -> bool {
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
                .is_ok_and(|path| matches_image(source, &path))
    }
}

fn matches_image(source: &str, path: &str) -> bool {
    path.eq_ignore_ascii_case(source)
        || path
            .rsplit_once('\\')
            .is_some_and(|(_, exe)| exe.eq_ignore_ascii_case(source))
}

fn unique_source(manager: &Manager, session: &Session, source: &HSTRING) -> Option<()> {
    let sessions = manager.GetSessions().ok()?;
    let source = source.to_string();
    let mut found = false;
    for i in 0..sessions.Size().ok()? {
        let s = sessions.GetAt(i).ok()?;
        if s.SourceAppUserModelId()
            .ok()?
            .to_string()
            .eq_ignore_ascii_case(&source)
        {
            if found || s != *session {
                return None;
            }
            found = true;
        }
    }
    found.then_some(())
}

pub(super) fn resolve(manager: &Manager, session: &Session, source: &HSTRING) -> Option<Binding> {
    if source.is_empty() {
        return None;
    }
    unique_source(manager, session, source)?;
    lookup(&source.to_string())
}

fn lookup(source: &str) -> Option<Binding> {
    let mut found = None;
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let outputs = devices
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .ok()?;
        for i in 0..outputs.GetCount().ok()? {
            let device = outputs.Item(i).ok()?;
            let mgr: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None).ok()?;
            let sessions = mgr.GetSessionEnumerator().ok()?;
            for j in 0..sessions.GetCount().ok()? {
                let session: IAudioSessionControl2 = sessions.GetSession(j).ok()?.cast().ok()?;
                // Some players also publish dormant cross-process sessions.
                // Never guess which inactive session will resume.
                if session.GetState().ok()? != AudioSessionStateActive
                    || session.IsSystemSoundsSession().0 == 0
                {
                    continue;
                }
                // GetProcessId may succeed with AUDCLNT_S_NO_SINGLE_PROCESS.
                // The generated wrapper discards that distinction.
                let mut pid = 0;
                let status = (session.vtable().GetProcessId)(session.as_raw(), &mut pid);
                if pid == 0 || !matches_process(source, pid) {
                    continue;
                }
                if status.0 != 0 || found.is_some() {
                    return None;
                }
                let raw = session.GetSessionInstanceIdentifier().ok()?;
                let key = raw.to_string();
                CoTaskMemFree(Some(raw.0.cast()));
                let key = key.ok()?;
                if key.is_empty() {
                    return None;
                }
                found = Some(Binding {
                    key,
                    volume: session.cast().ok()?,
                });
            }
        }
    }
    found
}

#[test]
fn exact_application_names_only() {
    let image = r"C:\Player\Music.exe";
    assert!(matches_image("music.exe", image));
    assert!(matches_image(image, image));
    assert!(!matches_image("Music", image));
    assert!(!matches_image("usic.exe", image));
    assert!(!matches_image(r"D:\Player\Music.exe", image));
}
