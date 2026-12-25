mod media_widget;
mod slots;
mod usage;
use crate::media::Track;
use lattide_config::Config;
use lattide_control::Command;
use media_widget::MediaSlot;
use slots::{Layout, Part, Slot, Widget};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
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
const CLASS: *const u16 = w!("Lattide.Bar");
#[derive(Default, PartialEq)]
struct Model {
    theme: lattide_config::Theme,
    title: String,
    echo: Option<String>,
    track: Option<Track>,
    slots: Vec<Slot>,
    workspace_names: [String; 9],
    cpu: String,
    memory: String,
    clock: String,
    counts: [usize; 9],
    current: usize,
    height: i32,
    width: i32,
    warning: bool,
    radius: i32,
}
impl Model {
    fn click(&self, x: i32) {
        let Some(&slot) = self.slots.iter().find(|slot| slot.contains(x)) else {
            return;
        };
        match slot.part {
            Part::Launcher => CLICK.set(Some(Command::Launcher)),
            Part::Workspace(index, _) => CLICK.set(Some(Command::Workspace(index as u8))),
            Part::Right(Widget::Center | Widget::Clock) => CLICK.set(Some(Command::Center)),
            Part::Right(Widget::Media) => {
                if let Some(track) = &self.track {
                    MediaSlot::new(slot, self.height).click(track, x, self.height);
                }
            }
            _ => {}
        }
    }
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
pub struct Bar {
    hwnd: HWND,
    floating: bool,
    echo: Option<(Instant, String)>,
    meter: usage::Meter,
}
impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            media_widget::stop();
        }
    }
}
impl Bar {
    pub fn floating(&self) -> bool {
        self.floating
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
            if h.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(Self {
                hwnd: h,
                floating,
                echo: None,
                meter: Default::default(),
            })
        }
    }
    pub fn notify(&mut self, message: String) {
        self.echo = Some((Instant::now() + Duration::from_millis(1450), message));
    }
    pub fn update(
        &mut self,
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
        if !config.key_echo
            || self
                .echo
                .as_ref()
                .is_some_and(|(until, _)| Instant::now() >= *until)
        {
            self.echo = None;
        }
        let mut widgets: Vec<_> = config
            .widgets
            .iter()
            .filter_map(|name| Widget::parse(name))
            .collect();
        let track = media_widget::snapshot(config.bar_media && widgets.contains(&Widget::Media));
        if track.is_none() {
            widgets.retain(|w| *w != Widget::Media);
        }
        if warning && !widgets.contains(&Widget::Center) {
            widgets.push(Widget::Center);
        }
        let (cpu, memory) = self.meter.read(&widgets);
        let slots = Layout {
            width,
            height,
            names: &config.workspace_names[..config.workspace_count(current, &counts)],
            widgets: &widgets,
        }
        .slots();
        let m = Model {
            theme: config.theme,
            slots,
            workspace_names: config.workspace_names.clone(),
            cpu,
            memory,
            track,
            echo: self.echo.as_ref().map(|(_, text)| text.clone()),
            title,
            clock,
            current,
            counts,
            width,
            height,
            warning,
            radius: if self.floating {
                (i32::from(config.bar_radius) * height + 18) / 36
            } else {
                0
            },
        };
        unsafe {
            let mut r = RECT::default();
            let changed = MODEL.with_borrow(|old| *old != m);
            let moved = GetWindowRect(self.hwnd, &mut r) == 0
                || [r.left, r.top, r.right - r.left, r.bottom - r.top] != [x, y, width, height];
            if !changed && !moved {
                return;
            }
            if self.floating
                && !crate::layered::paint(self.hwnd, [x, y, width, height], m.radius, 255, |dc| {
                    paint(dc, &m)
                })
            {
                return;
            }
            if moved {
                SetWindowPos(
                    self.hwnd,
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
                    if !self.floating {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            });
        }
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
            MODEL.with_borrow(|m| m.click(x));
            0
        }
        WM_RBUTTONUP => {
            CLICK.set(Some(Command::Settings));
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
fn gdi(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn paint(dc: HDC, m: &Model) {
    let colors = crate::bar_palette(m.theme);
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
            gdi(colors.base),
        );
        let muted = gdi(colors.muted);
        for &slot in &m.slots {
            let Slot {
                left: l,
                right: r,
                part,
            } = slot;
            match part {
                Part::Launcher => label("LT", l, r, gdi(colors.accent)),
                Part::Workspace(index, named) => {
                    let selected = m.current == index;
                    if selected {
                        fill(
                            RECT {
                                left: l + 2,
                                right: r - 2,
                                top: 4,
                                bottom: h - 4,
                            },
                            gdi(colors.accent),
                        );
                    }
                    let name = if named {
                        m.workspace_names[index].clone()
                    } else {
                        (index + 1).to_string()
                    };
                    label(
                        &name,
                        l + 2,
                        r - 2,
                        if selected {
                            gdi(colors.base)
                        } else if m.counts[index] > 0 {
                            gdi(colors.text)
                        } else {
                            muted
                        },
                    );
                }
                Part::Title => {
                    if let Some(echo) = &m.echo {
                        let mid = (l + r) / 2;
                        let radius = (r - l).min((echo.chars().count() as i32 + 6) * h / 3) / 2;
                        fill(
                            RECT {
                                left: mid - radius,
                                right: mid + radius,
                                top: h / 8,
                                bottom: h - h / 8,
                            },
                            gdi(colors.accent),
                        );
                        label(echo, mid - radius, mid + radius, gdi(colors.base));
                    } else {
                        label(&m.title, l, r, gdi(colors.text));
                    }
                }
                Part::Right(Widget::Center) => label(
                    if m.warning { "! TOML" } else { "控制中心" },
                    l,
                    r,
                    if m.warning {
                        0x799bff
                    } else {
                        gdi(colors.accent)
                    },
                ),
                Part::Right(Widget::Clock) => label(&m.clock, l, r, gdi(colors.text)),
                Part::Right(Widget::Cpu) => label(&m.cpu, l, r, gdi(colors.text)),
                Part::Right(Widget::Memory) => label(&m.memory, l, r, gdi(colors.text)),
                Part::Right(Widget::Media) => {
                    if let Some(track) = &m.track {
                        MediaSlot::new(slot, h).draw(track, dc, h, colors, label);
                    }
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
impl Bar {
    pub fn probe_click(&self) {
        unsafe {
            SendMessageW(self.hwnd, WM_LBUTTONUP, 0, (height() * 2 + 4) as _);
        }
    }
}
