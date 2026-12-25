use super::*;
use std::{cell::RefCell, collections::VecDeque};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
const CLASS: *const u16 = w!("Lattide.ColumnTabs.1");
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Action {
    Select(usize),
    Close(usize),
    Reorder(usize, usize),
    Detach(usize),
}
struct Input {
    strip: Strip,
    pressed: Option<(usize, [i32; 2])>,
    middle: Option<usize>,
    target: Option<usize>,
}
thread_local! {
    static WINDOWS:RefCell<HashMap<usize,Input>>=RefCell::default();
    static EVENTS:RefCell<VecDeque<Action>>=RefCell::default();
}
pub(crate) fn take() -> Option<Action> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}
pub(super) fn forget(h: HWND) {
    WINDOWS.with_borrow_mut(|all| all.remove(&(h as usize)));
}
pub(super) fn set(h: HWND, strip: &Strip) -> Option<usize> {
    WINDOWS.with_borrow_mut(|all| {
        let value = all.entry(h as usize).or_insert_with(|| Input {
            strip: strip.clone(),
            pressed: None,
            middle: None,
            target: None,
        });
        if value.strip != *strip {
            if value.strip.ids != strip.ids || value.strip.mode != strip.mode {
                value.pressed = None;
                value.middle = None;
                value.target = None;
            }
            value.strip = strip.clone();
        }
        value.target
    })
}
pub(super) fn create() -> Option<HWND> {
    unsafe {
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_HAND),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CLASS,
            w!("Lattide"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        (!hwnd.is_null()).then_some(hwnd)
    }
}
impl Input {
    fn handle(&mut self, msg: u32, wp: usize, p: [i32; 2]) -> Option<Action> {
        let hit = self.strip.hit(p);
        match msg {
            WM_MOUSEWHEEL => {
                let n = self.strip.ids.len();
                let step = if (wp >> 16) as i16 > 0 { n - 1 } else { 1 };
                return Some(Action::Select(
                    self.strip.ids[(self.strip.selected + step) % n],
                ));
            }
            WM_MBUTTONDOWN => self.middle = hit,
            WM_MBUTTONUP => {
                return self
                    .middle
                    .take()
                    .filter(|id| Some(*id) == hit)
                    .map(Action::Close);
            }
            WM_LBUTTONDOWN => self.pressed = hit.map(|id| (id, p)),
            WM_CAPTURECHANGED | WM_CANCELMODE => {
                self.pressed = None;
                self.middle = None;
                self.target = None;
            }
            WM_MOUSEMOVE if self.pressed.is_some() => self.target = hit,
            WM_LBUTTONUP => {
                self.target = None;
                let (id, start) = self.pressed.take()?;
                let [x, y] = p;
                let [w, h] = self.strip.size;
                if x < -16 || x >= w + 16 || y < -16 || y >= h + 16 {
                    return Some(Action::Detach(id));
                }
                if let Some(other) = hit {
                    if other != id && (x - start[0]).abs().max((y - start[1]).abs()) >= 5 {
                        return Some(Action::Reorder(id, other));
                    }
                    return Some(Action::Select(id));
                }
            }
            _ => {}
        }
        None
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        // NOACTIVATE windows may lose mouse-up outside their client area.
        // Watch only a physical left-button drag and finish it exactly once.
        WM_TIMER if wp == 1 => unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
            if GetAsyncKeyState(1) >= 0 {
                let mut p = POINT::default();
                if GetCursorPos(&mut p) != 0 && ScreenToClient(h, &mut p) != 0 {
                    SendMessageW(h, WM_LBUTTONUP, 0, ((p.y << 16) | (p.x & 65535)) as _);
                } else {
                    SendMessageW(h, WM_CANCELMODE, 0, 0);
                }
            }
            0
        },
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEMOVE
        | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_CANCELMODE => {
            let p = [lp as i16 as i32, (lp >> 16) as i16 as i32];
            let action =
                WINDOWS.with_borrow_mut(|all| all.get_mut(&(h as usize))?.handle(msg, wp, p));
            if let Some(a) = action {
                EVENTS.with_borrow_mut(|events| events.push_back(a));
            }
            // Changing capture can immediately re-enter proc.
            unsafe {
                if matches!(msg, WM_LBUTTONDOWN | WM_MBUTTONDOWN) {
                    SetCapture(h);
                }
                if msg == WM_LBUTTONDOWN
                    && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(1) < 0
                {
                    SetTimer(h, 1, 24, None);
                }
                if matches!(msg, WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED) {
                    KillTimer(h, 1);
                }
                if matches!(msg, WM_LBUTTONUP | WM_MBUTTONUP | WM_CANCELMODE) {
                    ReleaseCapture();
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
