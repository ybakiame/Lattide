//! Snapshot + invalidation protocol. Only scalar values cross process boundaries.
use super::*;
const REV: *const u16 = w!("lattide.layout.rev.1");
const HEADER: *const u16 = w!("lattide.layout.header.1");
const LISTENER: *const u16 = w!("Lattide.Listener.1");
const SUBSCRIBE: u32 = WM_APP + 0x149;
const CHANGED: u32 = WM_APP + 0x14a;
const ACTIVATE: u32 = WM_APP + 0x14b;
const LIMIT: usize = 1024;

fn key(index: usize) -> Vec<u16> {
    format!("lattide.layout.1.{index}")
        .encode_utf16()
        .chain([0])
        .collect()
}

impl Entry {
    fn pack(&self) -> usize {
        (self.workspace + 1)
            | (usize::from(self.tabbed) << 4)
            | (usize::from(self.floating) << 5)
            | (usize::from(self.active) << 6)
            | (usize::from(self.expanded) << 7)
            | (usize::from(self.minimized) << 8)
            | (self.column.min(1023) << 9)
            | (self.row.min(1023) << 19)
            | (usize::from(self.width) << 29)
            | (usize::from(self.selected) << 37)
            | (self.rows.min(LIMIT) << 38)
    }
    fn unpack(id: usize, n: usize) -> Option<Self> {
        if id == 0 || !(1..=9).contains(&(n & 15)) {
            return None;
        }
        Some(Self {
            id,
            workspace: (n & 15) - 1,
            tabbed: n & 16 != 0,
            floating: n & 32 != 0,
            active: n & 64 != 0,
            expanded: n & 128 != 0,
            minimized: n & 256 != 0,
            column: (n >> 9) & 1023,
            row: (n >> 19) & 1023,
            width: (n >> 29) as u8,
            selected: n & (1 << 37) != 0,
            rows: (n >> 38) & 2047,
        })
    }
}

#[derive(Default)]
pub(super) struct Publisher {
    last: Option<Layout>,
    revision: usize,
    listeners: Vec<HWND>,
}
fn listener(h: HWND) -> bool {
    let mut name = [0; 48];
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) };
    n > 0
        && name[..n as usize]
            .iter()
            .copied()
            .eq("Lattide.Listener.1".encode_utf16())
}
impl Server {
    pub fn publish_layout(&mut self, mut state: Layout) {
        let bus = &mut self.layout;
        state.windows.truncate(LIMIT);
        if bus.last.as_ref() == Some(&state) {
            return;
        }
        let header = (state.current + 1)
            | (usize::from(state.paused) << 4)
            | (usize::from(state.warning) << 5)
            | (state.windows.len() << 8);
        // A zero revision means a write is in progress. Readers retry on a changed revision.
        unsafe {
            RemovePropW(self.h, REV);
            bus.revision = bus.revision.wrapping_add(1).max(1);
            for (i, entry) in state.windows.iter().enumerate() {
                if bus.last.as_ref().and_then(|s| s.windows.get(i)) == Some(entry) {
                    continue;
                }
                if SetPropW(self.h, key(2 * i).as_ptr(), entry.id as HANDLE) == 0
                    || SetPropW(self.h, key(2 * i + 1).as_ptr(), entry.pack() as HANDLE) == 0
                {
                    bus.last = None;
                    return;
                }
            }
            if let Some(old) = &bus.last {
                for i in state.windows.len() * 2..old.windows.len() * 2 {
                    RemovePropW(self.h, key(i).as_ptr());
                }
            }
            if SetPropW(self.h, HEADER, header as HANDLE) == 0
                || SetPropW(self.h, REV, bus.revision as HANDLE) == 0
            {
                bus.last = None;
                return;
            }
            bus.last = Some(state);
            bus.listeners
                .retain(|&h| listener(h) && PostMessageW(h, CHANGED, bus.revision, 0) != 0);
        }
    }
    pub fn subscribe(&mut self, msg: &MSG) -> bool {
        if msg.hwnd != self.h || msg.message != SUBSCRIBE {
            return false;
        }
        let h = msg.wParam as HWND;
        let subscribers = &mut self.layout.listeners;
        subscribers.retain(|&old| old != h && listener(old));
        if msg.lParam == 1 && subscribers.len() < 64 && listener(h) {
            subscribers.push(h);
            unsafe {
                PostMessageW(h, CHANGED, self.layout.revision, 0);
            }
        }
        true
    }
    pub fn activation(&self, msg: &MSG) -> Option<usize> {
        if msg.hwnd != self.h || msg.message != ACTIVATE {
            return None;
        }
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(msg.wParam as HWND, &mut pid);
        }
        (pid != 0 && pid == msg.lParam as u32).then_some(msg.wParam)
    }
}
pub fn layout() -> Option<Layout> {
    let h = manager();
    if h.is_null() {
        return None;
    }
    let get = |name| unsafe { GetPropW(h, name) as usize };
    for _ in 0..3 {
        let revision = get(REV);
        let header = get(HEADER);
        if revision == 0 || !(1..=9).contains(&(header & 15)) || header >> 8 > LIMIT {
            std::thread::yield_now();
            continue;
        }
        let rows = (0..header >> 8)
            .map(|i| Entry::unpack(get(key(2 * i).as_ptr()), get(key(2 * i + 1).as_ptr())))
            .collect::<Option<Vec<_>>>();
        if revision == get(REV) {
            return Some(Layout {
                current: (header & 15) - 1,
                paused: header & 16 != 0,
                warning: header & 32 != 0,
                windows: rows?,
            });
        }
    }
    None
}

pub fn window_label(id: usize) -> String {
    let mut buf = [0; 256];
    let n = unsafe { GetWindowTextW(id as HWND, buf.as_mut_ptr(), 256) };
    if n > 0 {
        return String::from_utf16_lossy(&buf[..n as usize]);
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(id as HWND, &mut pid);
    }
    executable(pid).unwrap_or_else(|| "无标题窗口".into())
}

pub fn activate(id: usize) -> Result<(), String> {
    let h = manager();
    let mut pid = 0;
    let mut owner = 0;
    unsafe {
        if h.is_null()
            || GetWindowThreadProcessId(id as HWND, &mut pid) == 0
            || GetWindowThreadProcessId(h, &mut owner) == 0
        {
            return Err("窗口已关闭".into());
        }
        AllowSetForegroundWindow(owner);
        if PostMessageW(h, ACTIVATE, id, pid as isize) == 0 {
            return Err("无法切换窗口".into());
        }
    }
    Ok(())
}

/// A subscriber gets the latest state on connection and on change, with no
/// synchronous calls into either the publisher or other subscribers.
pub fn watch(mut emit: impl FnMut(Layout) -> bool) -> Result<(), String> {
    let h = manager();
    if h.is_null() {
        return Err("管理器未运行".into());
    }
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpszClassName: LISTENER,
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            ..Default::default()
        };
        RegisterClassW(&class);
        let client = CreateWindowExW(
            0,
            LISTENER,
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
        );
        if client.is_null() {
            return Err("无法创建监听窗口".into());
        }
        let result = (|| {
            if PostMessageW(h, SUBSCRIBE, client as usize, 1) == 0 {
                return Err("无法订阅".into());
            }
            let mut last = None;
            let mut msg = MSG::default();
            while manager() == h {
                MsgWaitForMultipleObjects(0, null(), 0, 1200, QS_ALLINPUT);
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.message == WM_QUIT {
                        return Ok(());
                    }
                    if msg.message != CHANGED {
                        DispatchMessageW(&msg);
                    }
                }
                let revision = GetPropW(h, REV) as usize;
                if last != Some(revision)
                    && let Some(state) = layout()
                {
                    if !emit(state) {
                        break;
                    }
                    last = Some(revision);
                }
            }
            Ok(())
        })();
        PostMessageW(h, SUBSCRIBE, client as usize, 0);
        DestroyWindow(client);
        result
    }
}

#[test]
fn metadata_roundtrip() {
    let entry = Entry {
        id: 123,
        workspace: 8,
        column: 777,
        row: 811,
        rows: LIMIT,
        selected: true,
        tabbed: true,
        floating: false,
        active: false,
        expanded: true,
        minimized: false,
        width: 67,
    };
    assert_eq!(Entry::unpack(entry.id, entry.pack()), Some(entry));
    assert_eq!(Entry::unpack(0, 1), None);
    assert_eq!(Entry::unpack(100, 0), None);
}

#[test]
fn active_float_has_no_selected_tab_or_column_size() {
    let entry = Entry {
        id: 74,
        active: true,
        floating: true,
        ..Entry::default()
    };
    assert_eq!(Entry::unpack(entry.id, entry.pack()), Some(entry));
}
