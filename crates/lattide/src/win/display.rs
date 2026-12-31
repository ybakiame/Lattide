//! Physical desktop coordinates. HMONITOR is only used for the current
//! enumeration, never as a persistent identity.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Display {
    pub id: lattide_control::DisplayId,
    pub primary: bool,
    pub bounds: Rect,
    pub work: Rect,
    pub dpi: i32,
    #[serde(skip)]
    pub handle: HMONITOR,
}

fn dimensions(r: RECT) -> Rect {
    [r.left, r.top, r.right - r.left, r.bottom - r.top]
}

impl Display {
    pub fn all() -> Result<Vec<Self>, String> {
        unsafe extern "system" fn collect(h: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> i32 {
            let list = unsafe { &mut *(data as *mut Vec<Display>) };
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if unsafe { GetMonitorInfoW(h, &mut info.monitorInfo) } == 0 {
                return 0;
            }
            let mut key = DefaultHasher::new();
            bar::display_id(&info).hash(&mut key);
            let mut x = 0;
            let mut y = 0;
            let dpi = if unsafe { GetDpiForMonitor(h, MDT_EFFECTIVE_DPI, &mut x, &mut y) } >= 0
                && x > 0
            {
                x
            } else {
                unsafe { GetDpiForSystem() }
            };
            list.push(Display {
                id: lattide_control::DisplayId::new(key.finish().max(1)).unwrap(),
                handle: h,
                bounds: dimensions(info.monitorInfo.rcMonitor),
                work: dimensions(info.monitorInfo.rcWork),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                dpi: dpi.max(96) as i32,
            });
            1
        }
        let mut list: Vec<Self> = Vec::new();
        let ok = unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(collect),
                (&mut list as *mut Vec<Self>) as LPARAM,
            )
        };
        list.sort_by_key(|s| (!s.primary, s.work[0], s.work[1]));
        if ok == 0
            || list.first().is_none_or(|s| !s.primary)
            || list.iter().enumerate().any(|(i, s)| {
                s.work[2] <= 0 || s.work[3] <= 0 || list[..i].iter().any(|other| other.id == s.id)
            })
        {
            return Err("无法获取完整的显示器布局".into());
        }
        Ok(list)
    }

    pub fn contains(&self, h: HWND) -> bool {
        !h.is_null() && unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONULL) == self.handle }
    }

    pub fn config_path(&self) -> std::path::PathBuf {
        // The primary flag can change while the manager is running.
        lattide_config::path().with_added_extension(self.id.to_string())
    }
}

// WINDOWPLACEMENT uses workspace coordinates. The adjustment is only
// the taskbar inset, not the absolute origin of the secondary monitor.
pub fn inset(h: HWND) -> [i32; 2] {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) } == 0 {
        return [0, 0];
    }
    [
        info.rcWork.left - info.rcMonitor.left,
        info.rcWork.top - info.rcMonitor.top,
    ]
}
