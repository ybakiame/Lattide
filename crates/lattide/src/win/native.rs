use super::*;

pub fn attr(h: HWND, k: i32) -> Option<u32> {
    let mut v = 0u32;
    unsafe { (DwmGetWindowAttribute(h, k as _, (&mut v as *mut u32).cast(), 4) >= 0).then_some(v) }
}
pub fn set_attr(h: HWND, k: i32, v: u32) -> bool {
    unsafe { DwmSetWindowAttribute(h, k as _, (&v as *const u32).cast(), 4) >= 0 }
}
// DWMWA_BORDER_COLOR is write-only on Windows 11 (DwmGetWindowAttribute returns E_INVALIDARG).
// Fall back to DWMWA_COLOR_DEFAULT whenever Windows 11 corner attributes are supported.
pub fn original_border(h: HWND, corner: Option<u32>) -> Option<u32> {
    attr(h, DWMWA_BORDER_COLOR).or_else(|| corner.map(|_| DWMWA_COLOR_DEFAULT))
}
pub fn frameless_client(h: HWND) -> bool {
    let Some([wx, wy, ww, wh]) = rect(h) else {
        return false;
    };
    let mut client = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        GetClientRect(h, &mut client) != 0
            && ClientToScreen(h, &mut origin) != 0
            && origin.x == wx
            && origin.y == wy
            && client.right - client.left == ww
            && client.bottom - client.top == wh
    }
}
pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut p);
    }
    p
}
pub fn rect(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe {
        (GetWindowRect(h, &mut r) != 0).then_some([
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
        ])
    }
}
/// Ask the application for the *outer* tracking size, in the same units as
/// GetWindowRect. Never wait indefinitely for another process's UI thread.
pub fn minimum_height(h: HWND) -> Option<i32> {
    unsafe {
        let mut info = MINMAXINFO::default();
        info.ptMinTrackSize.x = GetSystemMetrics(SM_CXMINTRACK);
        info.ptMinTrackSize.y = GetSystemMetrics(SM_CYMINTRACK);
        info.ptMaxTrackSize.x = GetSystemMetrics(SM_CXMAXTRACK);
        info.ptMaxTrackSize.y = GetSystemMetrics(SM_CYMAXTRACK);
        let ok = SendMessageTimeoutW(
            h,
            WM_GETMINMAXINFO,
            0,
            (&mut info as *mut MINMAXINFO) as LPARAM,
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            16,
            null_mut(),
        );
        (ok != 0).then_some(info.ptMinTrackSize.y.max(1))
    }
}
pub const MOVE: u32 = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER;
pub fn position(h: HWND, [x, y, w, height]: Rect) -> bool {
    unsafe { SetWindowPos(h, null_mut(), x, y, w, height, MOVE | SWP_ASYNCWINDOWPOS) != 0 }
}
pub fn ex(h: HWND) -> u32 {
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 }
}
fn layered(h: HWND, on: bool) -> bool {
    let old = ex(h);
    let style = if on {
        old | WS_EX_LAYERED
    } else {
        old & !WS_EX_LAYERED
    };
    if style == old {
        return true;
    }
    unsafe {
        SetLastError(0);
        SetWindowLongW(h, GWL_EXSTYLE, style as i32) != 0 || GetLastError() == 0
    }
}
pub fn opacity(h: HWND, alpha: u8) -> bool {
    if alpha == 255 {
        return layered(h, false);
    }
    if !layered(h, true) {
        return false;
    }
    if unsafe { SetLayeredWindowAttributes(h, 0, alpha, LWA_ALPHA) } == 0 {
        layered(h, false);
        return false;
    }
    true
}
pub fn title(h: HWND) -> String {
    let mut b = [0; 256];
    let n = unsafe { GetWindowTextW(h, b.as_mut_ptr(), 256) };
    String::from_utf16_lossy(&b[..n as usize])
}
pub fn exe(h: HWND) -> Option<String> {
    lattide_control::executable(pid(h))
}
pub fn work() -> Rect {
    unsafe {
        let mut r = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
        [r.left, r.top, r.right - r.left, r.bottom - r.top]
    }
}
pub fn primary(h: HWND) -> bool {
    unsafe {
        MonitorFromWindow(h, MONITOR_DEFAULTTONULL)
            == MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)
    }
}
pub fn eligible(h: HWND) -> bool {
    manageable(h, false)
}

pub fn manageable(h: HWND, include_iconic: bool) -> bool {
    unsafe {
        if pid(h) == std::process::id()
            || IsWindowVisible(h) == 0
            || (!include_iconic && IsIconic(h) != 0)
            || IsZoomed(h) != 0
            || !GetWindow(h, GW_OWNER).is_null()
            || IsHungAppWindow(h) != 0
        {
            return false;
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let required = WS_CAPTION | WS_THICKFRAME;
        style & required == required
            && style & WS_CHILD == 0
            && ex(h) & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST) == 0
            && attr(h, DWMWA_CLOAKED).unwrap_or_default() == 0
    }
}
pub fn windows() -> Vec<usize> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> i32 {
        unsafe {
            (*(l as *mut Vec<usize>)).push(h as usize);
        }
        1
    }
    let mut ids = Vec::new();
    unsafe {
        EnumWindows(Some(collect), (&mut ids as *mut Vec<usize>) as _);
    }
    ids.reverse();
    ids
}
pub fn motion() -> bool {
    let mut value = 0i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut value as *mut i32).cast(),
            0,
        ) != 0
            && value != 0
    }
}

pub fn fullscreen(h: HWND) -> bool {
    unsafe {
        if h.is_null()
            || IsIconic(h) != 0
            || IsWindowVisible(h) == 0
            || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION
            || ex(h) & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
            || h == GetShellWindow()
            || h == GetDesktopWindow()
        {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONULL);
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return false;
        }
        let r = info.rcMonitor;
        rect(h).is_some_and(|[x, y, w, height]| {
            x <= r.left && y <= r.top && x + w >= r.right && y + height >= r.bottom
        })
    }
}
pub fn class_name(h: HWND) -> String {
    let mut b = [0; 256];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 256) };
    String::from_utf16_lossy(&b[..n as usize])
}

const CAPTION_HOST_TOP_CLASSES: &[&str] = &["ApplicationFrameWindow", "CabinetWClass"];
const CAPTION_HOST_CHILD_CLASSES: &[&str] = &[
    "InputNonClientPointerSource",
    "Microsoft.UI.Content.DesktopChildSiteBridge",
    "Windows.UI.Composition.DesktopWindowContentBridge",
    "TITLE_BAR_SCAFFOLDING_WINDOW_CLASS",
    "ApplicationFrameTitleBarWindow",
];

/// Detect Windows 11 UWP / WinUI / XAML Islands windows whose extended caption
/// renders inside the DWM non-client frame and leaks black corners if clipped.
pub fn has_caption_host(h: HWND) -> bool {
    let top = class_name(h);
    if CAPTION_HOST_TOP_CLASSES.contains(&top.as_str()) {
        return true;
    }
    unsafe extern "system" fn inspect(child: HWND, found: LPARAM) -> i32 {
        let name = class_name(child);
        if CAPTION_HOST_CHILD_CLASSES.contains(&name.as_str()) {
            unsafe {
                *(found as *mut bool) = true;
            }
            return 0;
        }
        1
    }
    let mut found = false;
    unsafe {
        EnumChildWindows(h, Some(inspect), (&mut found as *mut bool) as LPARAM);
    }
    found
}
