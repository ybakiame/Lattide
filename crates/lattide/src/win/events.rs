use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::{
    System::{StationsAndDesktops::*, SystemInformation::GetTickCount64},
    UI::Accessibility::*,
};
static DIRTY: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn notify(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if !h.is_null() && object == 0 && child == 0 {
        if matches!(event, EVENT_SYSTEM_MOVESIZESTART | EVENT_SYSTEM_MOVESIZEEND) {
            MOVES.with_borrow_mut(|v| v.push((h as usize, event == EVENT_SYSTEM_MOVESIZESTART)));
        }
        DIRTY.store(true, Ordering::Relaxed)
    }
}

pub struct Events {
    hooks: Vec<HWINEVENTHOOK>,
    last_tick: u64,
    pub sleeping: bool,
}
impl Events {
    pub fn new() -> Self {
        let mut hooks = vec![];
        for (first, last) in [
            (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        ] {
            let hook = unsafe {
                SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(notify),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if !hook.is_null() {
                hooks.push(hook)
            }
        }
        Self {
            hooks,
            last_tick: unsafe { GetTickCount64() },
            sleeping: false,
        }
    }
    pub fn changed(&self) -> bool {
        DIRTY.swap(false, Ordering::Relaxed)
    }
    pub fn resume(&mut self) -> bool {
        self.observe(unsafe { GetTickCount64() }, input_desktop())
    }
    fn observe(&mut self, now: u64, available: bool) -> bool {
        let gap = now.saturating_sub(self.last_tick);
        self.last_tick = now;
        let prior = self.sleeping;
        self.sleeping = !available;
        !self.sleeping && (prior || gap > 3000)
    }
}
impl Drop for Events {
    fn drop(&mut self) {
        for h in self.hooks.drain(..) {
            unsafe {
                UnhookWinEvent(h);
            }
        }
    }
}
fn input_desktop() -> bool {
    unsafe {
        let h = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if h.is_null() {
            return false;
        }
        let name = |desk| {
            let mut buf = [0u16; 260];
            let mut len = 0;
            (GetUserObjectInformationW(desk, UOI_NAME, buf.as_mut_ptr().cast(), 520, &mut len) != 0)
                .then_some(buf)
        };
        let same = name(h).is_some_and(|s| Some(s) == name(GetThreadDesktop(GetCurrentThreadId())));
        CloseDesktop(h);
        same
    }
}

thread_local! {static MOVES:std::cell::RefCell<Vec<(usize,bool)>>=const{std::cell::RefCell::new(Vec::new())};}
pub fn moves() -> Vec<(usize, bool)> {
    MOVES.take()
}
pub fn moving() -> Option<usize> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    (unsafe { GetGUIThreadInfo(0, &mut info) } != 0
        && info.flags & GUI_INMOVESIZE != 0
        && !info.hwndMoveSize.is_null())
    .then_some(info.hwndMoveSize as usize)
}

#[test]
fn desktop_return_and_long_stalls_each_reset_once() {
    let mut events = Events {
        hooks: vec![],
        last_tick: 0,
        sleeping: false,
    };
    assert!(!events.observe(3000, true));
    assert!(!events.observe(3100, false));
    assert!(!events.observe(9800, false));
    assert!(events.sleeping);
    assert!(events.observe(9900, true));
    assert!(!events.sleeping);
    assert!(!events.observe(10000, true));
    assert!(events.observe(14000, true));
    assert!(!events.observe(14050, true));
}
