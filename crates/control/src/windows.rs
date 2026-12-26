use super::*;
use lattide_config::shortcuts::{Overrides, catalog, resolve};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};

mod receipt;
pub use receipt::*;
mod feeds;
mod layout;
pub use layout::*;
const CLASS: *const u16 = w!("Lattide.Manager.1");
// A Rust UI component can run on a different thread than the platform's
// native window pump. Service only this client's own message-only HWND.
fn drain_client(h: HWND, kind: u32) {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, h, kind, kind, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            DispatchMessageW(&msg);
        }
    }
}
fn manager() -> HWND {
    unsafe { FindWindowExW(HWND_MESSAGE, null_mut(), CLASS, null()) }
}
fn property(id: usize) -> Vec<u16> {
    format!("lattide.key.{id}")
        .encode_utf16()
        .chain([0])
        .collect()
}
pub fn status() -> Option<Active> {
    let h = manager();
    if h.is_null() {
        return None;
    }
    let mut active = Active::new();
    for binding in catalog() {
        let packed = unsafe { GetPropW(h, property(binding.id).as_ptr()) } as u32;
        if packed != 0 {
            active.insert(
                binding.id,
                Chord {
                    mods: packed >> 16,
                    vk: packed & 65535,
                },
            );
        }
    }
    Some(active)
}
pub fn quit() -> Result<(), String> {
    let h = manager();
    if h.is_null() {
        return Err("Lattide 未运行".into());
    }
    if unsafe { PostMessageW(h, WM_CLOSE, 0, 0) } == 0 {
        return Err("无法通知 Lattide，请检查进程权限".into());
    }
    Ok(())
}
fn register(id: i32, c: Chord) -> bool {
    unsafe { RegisterHotKey(null_mut(), id, c.mods | MOD_NOREPEAT, c.vk) != 0 }
}
fn unregister(id: i32) {
    unsafe {
        UnregisterHotKey(null_mut(), id);
    }
}
pub fn available(c: Chord) -> bool {
    const PROBE: i32 = 0x3ffe;
    if !register(PROBE, c) {
        return false;
    }
    unregister(PROBE);
    true
}
unsafe extern "system" fn handler(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_CLOSE {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// Lives on the thread pumping WM_HOTKEY. Retain registrations during edits
/// so that a rejected draft never removes a working quit shortcut.
pub struct Server {
    h: HWND,
    slots: BTreeMap<Chord, i32>,
    layout: layout::Publisher,
    feeds: feeds::Publisher,
    recent: std::collections::VecDeque<(usize, usize)>,
    actions: BTreeMap<i32, (usize, String)>,
}
impl Server {
    pub fn new(keys: &Overrides) -> Result<Self, String> {
        if !manager().is_null() {
            return Err("Lattide 已运行".into());
        }
        let h = unsafe {
            let instance = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpszClassName: CLASS,
                lpfnWndProc: Some(handler),
                hInstance: instance,
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                0,
                CLASS,
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null(),
            )
        };
        if h.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let mut s = Self {
            h,
            layout: Default::default(),
            feeds: Default::default(),
            recent: Default::default(),
            slots: Default::default(),
            actions: Default::default(),
        };
        s.apply(keys)?;
        Ok(s)
    }
    pub fn action(&self, slot: usize) -> Option<(usize, &str)> {
        self.actions
            .get(&(slot as i32))
            .map(|(id, label)| (*id, label.as_str()))
    }
    pub fn apply(&mut self, keys: &Overrides) -> Result<(), String> {
        let list = resolve(keys)?;
        let mut next = BTreeMap::new();
        let mut actions = BTreeMap::new();
        let mut added = vec![];
        for b in &list {
            let mut registered = false;
            for chord in std::iter::once(b.requested).chain(b.fallback) {
                if next.contains_key(&chord)
                    || (chord != b.requested && list.iter().any(|other| other.requested == chord))
                {
                    continue;
                }
                let slot = if let Some(slot) = self.slots.get(&chord) {
                    *slot
                } else {
                    let preferred = b.id as i32;
                    let free =
                        |id: &i32| !self.actions.contains_key(id) && !actions.contains_key(id);
                    let slot = if free(&preferred) {
                        preferred
                    } else {
                        (512..1024).find(free).unwrap()
                    };
                    if !register(slot, chord) {
                        continue;
                    }
                    added.push(slot);
                    slot
                };
                next.insert(chord, slot);
                actions.insert(slot, (b.id, format!("{}   ·   {}", chord.label(), b.title)));
                registered = true;
                break;
            }
            if !registered
                && (b.id == b'Q' as usize || (!self.slots.is_empty() && keys.contains_key(&b.name)))
            {
                for slot in added {
                    unregister(slot);
                }
                return Err(format!(
                    "{} 的快捷键 {} 已被占用",
                    b.title,
                    b.requested.label()
                ));
            }
        }
        for (&chord, &slot) in &self.slots {
            if !next.contains_key(&chord) {
                unregister(slot);
            }
        }
        for b in &list {
            let prop = property(b.id);
            if let Some((chord, _)) = next.iter().find(|(_, slot)| actions[slot].0 == b.id) {
                let packed = (chord.mods << 16) | chord.vk;
                unsafe {
                    SetPropW(self.h, prop.as_ptr(), packed as HANDLE);
                }
            } else {
                unsafe {
                    RemovePropW(self.h, prop.as_ptr());
                }
            }
        }
        self.slots = next;
        self.actions = actions;
        Ok(())
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        for &slot in self.slots.values() {
            unregister(slot);
        }
        unsafe {
            DestroyWindow(self.h);
        }
    }
}

const STATE: *const u16 = w!("lattide.state.v1");
const BUILD: *const u16 = w!("lattide.build.v2");
const SOURCE: *const u16 = w!("lattide.build.source.v2");
const EFFECTS: *const u16 = w!("lattide.effects.v1");
const PID: *const u16 = w!("lattide.pid.v1");
impl Server {
    pub fn publish_build(
        &self,
        (source, info): (Option<lattide_config::BuildSource>, build::Diagnostics),
    ) {
        let key = source.map_or(0, |s| u64::from_le_bytes(s.bytes()));
        unsafe {
            // Invalidate the previous snapshot before switching channels.
            if GetPropW(self.h, SOURCE) as u64 != key {
                RemovePropW(self.h, BUILD);
                if key == 0 {
                    RemovePropW(self.h, SOURCE);
                } else if SetPropW(self.h, SOURCE, key as HANDLE) == 0 {
                    return;
                }
            }
            if info.status == build::Status::Off {
                RemovePropW(self.h, BUILD);
            } else {
                SetPropW(self.h, BUILD, info.pack() as HANDLE);
            }
        }
    }
    pub fn publish(
        &self,
        current: usize,
        paused: bool,
        warning: bool,
        pid: u32,
        effects: Option<&lattide_config::Effects>,
    ) {
        let state = (current + 1) | ((paused as usize) << 4) | ((warning as usize) << 5);
        unsafe {
            let flags = effects.map_or(0, |e| {
                usize::from(e.active)
                    | (usize::from(e.inactive) << 8)
                    | (usize::from(e.enabled) << 16)
            });
            SetPropW(self.h, EFFECTS, flags as HANDLE);
            SetPropW(self.h, PID, pid as HANDLE);
            SetPropW(self.h, STATE, state as HANDLE);
        }
    }
}
pub fn snapshot() -> Option<Snapshot> {
    let h = manager();
    if h.is_null() {
        return None;
    }
    let state = unsafe { GetPropW(h, STATE) } as usize;
    let pid = unsafe { GetPropW(h, PID) } as u32;
    if !(1..=9).contains(&(state & 15)) {
        return None;
    }
    let e = unsafe { GetPropW(h, EFFECTS) } as usize;
    let (build_source, build) = unsafe {
        let id = GetPropW(h, SOURCE) as u64;
        let info = build::Diagnostics::unpack(GetPropW(h, BUILD) as u64);
        if id == GetPropW(h, SOURCE) as u64 && info.status != build::Status::Off {
            (
                lattide_config::BuildSource::from_bytes(id.to_le_bytes()),
                info,
            )
        } else {
            Default::default()
        }
    };
    Some(Snapshot {
        widget_hosts: feeds::read(h),
        build,
        build_source,
        effects: (e != 0).then_some(FocusEffects {
            active: e as u8,
            inactive: (e >> 8) as u8,
            enabled: e & (1 << 16) != 0,
        }),
        current: (state & 15) - 1,
        paused: state & 16 != 0,
        warning: state & 32 != 0,
        exe: executable(pid),
    })
}
pub fn executable(id: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::*;
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if p.is_null() {
            return None;
        }
        let mut path = [0; 4096];
        let mut len = 4096;
        let ok = QueryFullProcessImageNameW(p, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(p);
        if ok == 0 {
            return None;
        }
        Some(
            String::from_utf16_lossy(&path[..len as usize])
                .rsplit('\\')
                .next()?
                .into(),
        )
    }
}

#[cfg(test)]
fn test_server() -> Server {
    // A private message-only publisher avoids desktop windows and hotkeys.
    let h = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        )
    };
    assert!(!h.is_null());
    Server {
        h,
        recent: Default::default(),
        slots: Default::default(),
        actions: Default::default(),
        layout: Default::default(),
        feeds: Default::default(),
    }
}
