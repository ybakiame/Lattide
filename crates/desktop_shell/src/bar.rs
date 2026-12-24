use nhwm_config::Config;
use nhwm_control::Command;
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
use std::cell::RefCell;
const CLASS: *const u16 = w!("NHWM.Bar");
#[derive(Default, PartialEq)]
struct Model {
    title: String,
    clock: String,
    counts: [usize; 9],
    current: usize,
    height: i32,
    width: i32,
    warning: bool,
    radius: i32,
}
thread_local! {
    static MODEL:RefCell<Model>=RefCell::default();
    static CLICK:std::cell::Cell<Option<Command>>=const{std::cell::Cell::new(None)};
}
pub fn click() -> Option<Command> {
    CLICK.take()
}
pub fn height() -> i32 {
    unsafe { GetDpiForSystem() as i32 * 36 / 96 }
}
pub fn margin(c: &Config) -> i32 {
    if c.bar_floating {
        i32::from(c.bar_margin)
    } else {
        0
    }
}
pub fn reserved(c: &Config) -> i32 {
    height() + margin(c)
}
pub struct Bar(HWND, bool);
impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Bar {
    pub fn floating(&self) -> bool {
        self.1
    }
    pub fn new(floating: bool) -> Result<Self, String> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: CLASS,
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | if floating { WS_EX_LAYERED } else { 0 },
                CLASS,
                w!("NHWM"),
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
            if h.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Self(h, floating))
        }
    }
    pub fn update(
        &self,
        area: [i32; 4],
        config: &Config,
        current: usize,
        counts: [usize; 9],
        title: String,
        warning: bool,
    ) {
        let [x, y, width, ..] = area;
        let inset = margin(config);
        let (x, y, width) = (x + inset, y + inset, (width - 2 * inset).max(1));
        let height = height();
        let mut t = SYSTEMTIME::default();
        unsafe {
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        }
        let clock = format!("{:02}:{:02}", t.wHour, t.wMinute);
        let m = Model {
            title,
            clock,
            current,
            counts,
            width,
            height,
            warning,
            radius: if self.1 {
                (i32::from(config.bar_radius) * height + 18) / 36
            } else {
                0
            },
        };
        unsafe {
            let mut r = RECT::default();
            let changed = MODEL.with_borrow(|old| *old != m);
            let moved = GetWindowRect(self.0, &mut r) == 0
                || [r.left, r.top, r.right - r.left, r.bottom - r.top] != [x, y, width, height];
            if !changed && !moved {
                return;
            }
            if self.1 && !paint_floating(self.0, &m, x, y) {
                return;
            }
            if moved {
                SetWindowPos(
                    self.0,
                    HWND_TOP,
                    x,
                    y,
                    width,
                    height,
                    SWP_SHOWWINDOW | SWP_NOACTIVATE,
                );
            }
            MODEL.with_borrow_mut(|old| {
                if *old != m {
                    *old = m;
                    if !self.1 {
                        InvalidateRect(self.0, null(), 0);
                    }
                }
            });
        }
    }
}
// Draw the same content into a premultiplied DIB. A window region would
// turn the outside curve into a staircase, especially at low display scale.
fn paint_floating(hwnd: HWND, m: &Model, x: i32, y: i32) -> bool {
    let (w, h) = (m.width, m.height);
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return false;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return false;
        }
        let old = SelectObject(dc, bitmap);
        paint(dc, m);
        GdiFlush();
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), w as usize * h as usize);
        let radius = m.radius.min(w / 2).min(h / 2);
        for (row, line) in pixels.chunks_exact_mut(w as usize).enumerate() {
            let dy = radius - (row as i32).min(h - 1 - row as i32);
            for px in line.iter_mut() {
                *px |= 0xff000000;
            }
            if dy <= 0 {
                continue;
            }
            for col in 0..radius {
                let d = ((radius - col) as f32 - 0.5).hypot(dy as f32 - 0.5);
                let alpha = ((radius as f32 + 0.5 - d).clamp(0., 1.) * 255.).round() as u32;
                for i in [col, w - 1 - col] {
                    let v = &mut line[i as usize];
                    let channel = |shift: u32| (((*v >> shift) & 255) * alpha + 127) / 255;
                    *v = alpha << 24 | channel(16) << 16 | channel(8) << 8 | channel(0);
                }
            }
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        let ok = UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE { cx: w, cy: h },
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0;
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ok
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                MODEL.with_borrow(|m| {
                    if m.radius == 0 {
                        paint(dc, m)
                    }
                });
                EndPaint(h, &ps);
            }
            0
        }
        WM_LBUTTONUP => {
            let x = (lp & 65535) as i32;
            MODEL.with_borrow(|m| {
                let n = x / m.height.max(1);
                if (2..11).contains(&n) {
                    CLICK.set(Some(Command::Workspace(n as u8 - 2)))
                } else if n < 2 {
                    CLICK.set(Some(Command::Launcher))
                } else if x >= m.width - 5 * m.height {
                    CLICK.set(Some(Command::Center))
                }
            });
            0
        }
        WM_RBUTTONUP => {
            CLICK.set(Some(Command::Settings));
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
const BASE: u32 = crate::bar_palette::BASE.swap_bytes() >> 8;
const ACCENT: u32 = crate::bar_palette::ACCENT.swap_bytes() >> 8;
const TEXT: u32 = crate::bar_palette::TEXT.swap_bytes() >> 8;
fn paint(dc: HDC, m: &Model) {
    let h = m.height;
    let fill = |r: RECT, c| unsafe {
        let brush = CreateSolidBrush(c);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
    };
    let label = |s: &str, l, r, c| unsafe {
        let mut area = RECT {
            left: l,
            right: r,
            top: 0,
            bottom: h,
        };
        SetTextColor(dc, c);
        DrawTextW(
            dc,
            wide(s).as_ptr(),
            -1,
            &mut area,
            DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    };
    unsafe {
        let font = CreateFontW(
            -h * 4 / 9,
            0,
            0,
            0,
            550,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        fill(
            RECT {
                left: 0,
                top: 0,
                right: m.width,
                bottom: h,
            },
            BASE,
        );
        label("NH", 0, h * 2, ACCENT);
        for (i, n) in m.counts.iter().enumerate() {
            let l = (i as i32 + 2) * h;
            let selected = m.current == i;
            if selected {
                fill(
                    RECT {
                        left: l + 2,
                        right: l + h - 2,
                        top: 4,
                        bottom: h - 4,
                    },
                    ACCENT,
                );
            }
            label(
                &(i + 1).to_string(),
                l,
                l + h,
                if selected {
                    BASE
                } else if *n > 0 {
                    TEXT
                } else {
                    crate::bar_palette::MUTED.swap_bytes() >> 8
                },
            );
        }
        label(&m.title, 11 * h, m.width - 5 * h, TEXT);
        label(
            if m.warning { "! TOML" } else { "控制中心" },
            m.width - 5 * h,
            m.width - 2 * h,
            if m.warning { 0x799bff } else { ACCENT },
        );
        label(&m.clock, m.width - 2 * h, m.width, TEXT);
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
impl Bar {
    pub fn probe_click(&self) {
        unsafe {
            SendMessageW(self.0, WM_LBUTTONUP, 0, (height() * 2 + 4) as _);
        }
    }
}
