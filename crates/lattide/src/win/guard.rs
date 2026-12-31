use super::*;
use lattide_visual_effects::recovery::Journal;
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    process::{Child, Stdio},
};

const MATERIAL: *const u16 = w!("Lattide.NativeMaterial.1");
const NC_FRAME: *const u16 = w!("Lattide.NativeFrame.1");
const TAG: *const u16 = w!("Lattide.Restore.1");
#[derive(Debug, Serialize, Deserialize, Default, Clone, Copy)]
pub struct Original {
    pub id: usize,
    pub pid: u32,
    pub rect: Rect,
    pub border: Option<u32>,
    #[serde(default)]
    pub corner: Option<u32>,
    #[serde(default)]
    pub backdrop: Option<u32>,
    pub cookie: usize,
    pub layered: bool,
}
impl Original {
    pub fn occupied(h: HWND) -> bool {
        unsafe { !GetPropW(h, TAG).is_null() }
    }
    pub fn valid(&self) -> bool {
        let h = self.id as HWND;
        self.cookie != 0
            && pid(h) == self.pid
            && unsafe { GetPropW(h, TAG) as usize == self.cookie }
    }
    // The system material can extend outside our clipping region.
    pub fn suppress_backdrop(&self) {
        let h = self.id as HWND;
        unsafe {
            if let Some(v @ 2..=4) = self.backdrop
                && attr(h, DWMWA_SYSTEMBACKDROP_TYPE) == Some(v)
                && SetPropW(h, MATERIAL, self.cookie as HANDLE) != 0
                && !set_attr(h, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE as u32)
            {
                RemovePropW(h, MATERIAL);
            }
        }
    }
    pub fn nc_suppressed(&self) -> bool {
        self.cookie != 0 && unsafe { GetPropW(self.id as HWND, NC_FRAME) as usize == self.cookie }
    }
    // Translucent frameless windows with DwmExtendFrameIntoClientArea(-1) keep
    // DWM non-client rendering enabled after SetWindowRgn and can paint unclipped
    // black corner triangles. Only disable NC rendering when the client area covers
    // the entire window so Windows never paints classic non-client chrome.
    pub fn suppress_nc_rendering(&self) -> bool {
        if self.nc_suppressed() {
            return true;
        }
        let h = self.id as HWND;
        unsafe {
            if self.cookie != 0
                && frameless_client(h)
                && attr(h, DWMWA_NCRENDERING_ENABLED) == Some(1)
                && corners::can_suppress(h)
                && SetPropW(h, NC_FRAME, self.cookie as HANDLE) != 0
            {
                if set_attr(h, DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED as u32) {
                    return true;
                }
                RemovePropW(h, NC_FRAME);
            }
            false
        }
    }
    pub fn restore_frame(&self) -> bool {
        let h = self.id as HWND;
        let mut ok = true;
        unsafe {
            if GetPropW(h, MATERIAL) as usize == self.cookie
                && self.cookie != 0
                && let Some(v) = self.backdrop
            {
                if attr(h, DWMWA_SYSTEMBACKDROP_TYPE) == Some(v)
                    || set_attr(h, DWMWA_SYSTEMBACKDROP_TYPE, v)
                {
                    RemovePropW(h, MATERIAL);
                } else {
                    ok = false;
                }
            }
            if GetPropW(h, NC_FRAME) as usize == self.cookie && self.cookie != 0 {
                if set_attr(h, DWMWA_NCRENDERING_POLICY, DWMNCRP_USEWINDOWSTYLE as u32) {
                    RemovePropW(h, NC_FRAME);
                } else {
                    ok = false;
                }
            }
        }
        ok
    }
    pub fn restore(&self) -> bool {
        if !self.valid() {
            return recovery::forget(self);
        }
        let h = self.id as HWND;
        let frame_ok = self.restore_frame();
        let alpha_ok = self.layered || opacity(h, 255);
        let border_ok = self.border.is_none_or(|v| {
            attr(h, DWMWA_BORDER_COLOR) == Some(v) || set_attr(h, DWMWA_BORDER_COLOR, v)
        });
        let corner_ok = self.corner.is_none_or(|v| {
            attr(h, DWMWA_WINDOW_CORNER_PREFERENCE) == Some(v)
                || set_attr(h, DWMWA_WINDOW_CORNER_PREFERENCE, v)
        });
        // Restoring the layered style can expose a previously hidden region.
        let clip_ok = corners::release(h);
        // A client that entered borderless fullscreen owns its screen bounds.
        // Restoring the old tile here would shrink a running game or video.
        let mut geometry_ok = fullscreen(h);
        unsafe {
            if !geometry_ok && (IsIconic(h) != 0 || IsZoomed(h) != 0) {
                // Preserve minimize/maximize state and change only the restore bounds.
                let mut wp = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as _,
                    ..Default::default()
                };
                if GetWindowPlacement(h, &mut wp) != 0 {
                    let [x, y, w, height] = self.rect;
                    let [ox, oy] = display::inset(h);
                    wp.rcNormalPosition = RECT {
                        left: x - ox,
                        top: y - oy,
                        right: x - ox + w,
                        bottom: y - oy + height,
                    };
                    wp.flags |= WPF_ASYNCWINDOWPLACEMENT;
                    geometry_ok = SetWindowPlacement(h, &wp) != 0;
                }
            } else if !geometry_ok {
                // Queue after any pending asynchronous layout change even if bounds still match.
                geometry_ok = position(h, self.rect);
            }
            if frame_ok && clip_ok && alpha_ok && border_ok && corner_ok && geometry_ok {
                RemovePropW(h, TAG);
                return recovery::forget(self);
            }
        }
        false
    }
}
pub struct Guard(Child, Vec<Original>);
impl Guard {
    pub fn start() -> Result<Self, String> {
        let child = Command::new(std::env::current_exe().map_err(err)?)
            .arg("--guard")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(err)?;
        Ok(Self(child, Vec::new()))
    }
    pub fn alive(&mut self) -> bool {
        // A window can be destroyed during restore, or a reader may briefly
        // deny file deletion. Never reposition a detached live client here.
        if !self.1.is_empty() {
            let mut pending = std::mem::take(&mut self.1);
            pending.retain(|o| {
                if o.valid() || !recovery::forget(o) {
                    return true;
                }
                if unsafe { GetPropW(o.id as HWND, TAG) }.is_null() {
                    let _ = self.send(o.id, None);
                }
                false
            });
            self.1 = pending;
        }
        matches!(self.0.try_wait(), Ok(None))
    }
    fn send(&mut self, id: usize, state: Option<Original>) -> Result<(), String> {
        let msg = serde_json::to_string(&(id, state)).map_err(|e| e.to_string())? + "\n";
        self.0
            .stdin
            .as_mut()
            .unwrap()
            .write_all(msg.as_bytes())
            .map_err(err)
    }
    pub fn attach(&mut self, id: usize) -> Result<Original, String> {
        let h = id as HWND;
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let cookie = ((std::process::id() as usize) << 32)
            | NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as usize;
        let corner = attr(h, DWMWA_WINDOW_CORNER_PREFERENCE);
        let o = Original {
            id,
            pid: pid(h),
            // A minimized window's screen rect is the icon parking position.
            // Capture its normal bounds so a subsequent quit never strands it there.
            rect: if unsafe { IsIconic(h) != 0 } {
                let mut wp = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as _,
                    ..Default::default()
                };
                if unsafe { GetWindowPlacement(h, &mut wp) } == 0 {
                    return Err(last());
                }
                let [ox, oy] = display::inset(h);
                let r = wp.rcNormalPosition;
                [r.left + ox, r.top + oy, r.right - r.left, r.bottom - r.top]
            } else {
                rect(h).ok_or_else(last)?
            },
            border: original_border(h, corner),
            corner,
            backdrop: attr(h, DWMWA_SYSTEMBACKDROP_TYPE),
            cookie,
            layered: ex(h) & WS_EX_LAYERED != 0,
        };
        if Original::occupied(h) {
            return Err("窗口已占用".into());
        }
        recovery::save(o)?;
        unsafe {
            if pid(h) != o.pid
                || !GetPropW(h, TAG).is_null()
                || SetPropW(h, TAG, cookie as HANDLE) == 0
            {
                recovery::forget(&o);
                return Err("窗口已占用或不可写".into());
            }
        }
        if let Err(e) = self.send(id, Some(o)) {
            unsafe {
                RemovePropW(h, TAG);
            }
            recovery::forget(&o);
            return Err(e);
        }
        Ok(o)
    }
    pub fn release(&mut self, o: Original) {
        if o.restore() {
            let _ = self.send(o.id, None);
        } else {
            self.1.push(o);
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}
pub fn watch() -> Result<(), String> {
    let mut journal = Journal::<Original>::default();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok((id, state)) = serde_json::from_str::<(usize, Option<Original>)>(&line) else {
            break;
        };
        match state {
            Some(o) => {
                journal.forget(id);
                journal.record(id, o)
            }
            None => journal.forget(id),
        }
    }
    for _ in 0..10 {
        if journal.restore(|_, o| o.restore()) == 0 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("部分窗口恢复失败".into())
}
impl Guard {
    pub fn interrupt_fixture(&mut self) -> Result<(), String> {
        self.0.kill().map_err(err)?;
        self.0.wait().map_err(err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_title_bar_keeps_nonclient_rendering() {
        unsafe extern "system" fn custom(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if msg == WM_NCCALCSIZE {
                return 0;
            }
            unsafe { DefWindowProcW(h, msg, w, l) }
        }
        unsafe {
            let class = w!("Lattide.ExtendedTitleTest");
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(custom),
                ..Default::default()
            });
            let config = Config::parse(lattide_config::DEFAULT).unwrap();
            for i in 0..100 {
                // The fixture is its own UI thread. Service messages between
                // cycles so the hung-window guard remains meaningful under load.
                pump();
                let name = if i % 2 == 0 {
                    "Notepad.exe"
                } else {
                    "explorer.exe"
                };
                let h = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    null(),
                    WS_OVERLAPPEDWINDOW,
                    -2000,
                    -2000,
                    480,
                    320,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                );
                assert!(!h.is_null());
                let tag = 1usize as HANDLE;
                assert_ne!(SetPropW(h, TAG, tag), 0);
                let supported = set_attr(h, DWMWA_BORDER_COLOR, 0x0000ff)
                    && attr(h, DWMWA_BORDER_COLOR) == Some(0x0000ff);
                let corner = attr(h, DWMWA_WINDOW_CORNER_PREFERENCE);
                let original = Original {
                    layered: false,
                    id: h as usize,
                    cookie: 1,
                    pid: pid(h),
                    rect: rect(h).unwrap(),
                    border: original_border(h, corner),
                    corner,
                    backdrop: attr(h, DWMWA_SYSTEMBACKDROP_TYPE),
                };
                let mut origin = POINT::default();
                assert_ne!(ClientToScreen(h, &mut origin), 0);
                assert_eq!(origin.y, original.rect[1]);
                let before = attr(h, DWMWA_NCRENDERING_ENABLED);
                let mut client = layers::Client::new(original, name.into());
                let mut effects = config.resolve(name).1;
                assert_eq!(effects.caption_compat, CaptionCompat::Force);
                effects.corner_radius = 24;
                effects.animation_ms = 0;
                client.tick(
                    Instant::now(),
                    effects.plan(original.rect, true, client.caps),
                    false,
                    true,
                );
                assert_eq!(attr(h, DWMWA_NCRENDERING_ENABLED), before);
                assert!(GetPropW(h, w!("Lattide.CornerMask.1")).is_null());
                if i % 10 == 0 {
                    // Exercise a hot reload from a previously clipped window.
                    effects.caption_compat = CaptionCompat::Off;
                    client.tick(
                        Instant::now(),
                        effects.plan(original.rect, true, client.caps),
                        false,
                        true,
                    );
                    effects.caption_compat = CaptionCompat::Force;
                    client.tick(
                        Instant::now(),
                        effects.plan(original.rect, true, client.caps),
                        false,
                        true,
                    );
                    assert!(GetPropW(h, w!("Lattide.CornerMask.1")).is_null());
                    // DWM can publish the previous frame immediately after SetWindowRgn.
                    for _ in 0..10 {
                        if attr(h, DWMWA_NCRENDERING_ENABLED) == before {
                            break;
                        }
                        pump();
                        DwmFlush();
                    }
                    assert_eq!(attr(h, DWMWA_NCRENDERING_ENABLED), before);
                }
                client.desktop_resumed(Instant::now() - Duration::from_secs(2));
                for focused in [true, false, true] {
                    let plan = effects.plan(original.rect, focused, client.caps);
                    client.tick(Instant::now(), plan, false, true);
                    assert_eq!(attr(h, DWMWA_NCRENDERING_ENABLED), before);
                    assert!(GetPropW(h, w!("Lattide.CornerMask.1")).is_null());
                    if supported {
                        assert_eq!(attr(h, DWMWA_BORDER_COLOR), Some(DWMWA_COLOR_NONE));
                    }
                }
                let after = attr(h, DWMWA_NCRENDERING_ENABLED);
                effects.enabled = false;
                client.tick(
                    Instant::now(),
                    effects.plan(original.rect, true, client.caps),
                    false,
                    true,
                );
                if supported {
                    assert_eq!(attr(h, DWMWA_BORDER_COLOR), original.border);
                }
                assert_eq!(attr(h, DWMWA_NCRENDERING_ENABLED), before);
                client.suspend();
                drop(client);
                DestroyWindow(h);
                if i == 99 {
                    println!("NC rendering {before:?} -> {after:?}, border tested={supported}");
                }
                assert_eq!(before, after);
            }
            UnregisterClassW(class, instance);
        }
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn release_during_borderless_fullscreen() {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT,
                w!("STATIC"),
                null(),
                WS_POPUP,
                50,
                50,
                480,
                320,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            assert_ne!(SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA), 0);
            let o = Original {
                id: h as usize,
                pid: pid(h),
                rect: rect(h).unwrap(),
                layered: true,
                cookie: ((std::process::id() as usize) << 32) | 1,
                ..Default::default()
            };
            let screen = [
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
            ];
            for (bounds, expected) in [(screen, screen), ([50, 50, 600, 400], o.rect)] {
                assert_ne!(SetPropW(h, TAG, o.cookie as HANDLE), 0);
                let [x, y, w, height] = bounds;
                assert_ne!(
                    SetWindowPos(
                        h,
                        HWND_BOTTOM,
                        x,
                        y,
                        w,
                        height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW
                    ),
                    0
                );
                assert_eq!(fullscreen(h), bounds == screen);
                assert!(corners::update(h, bounds, 25));
                assert!(o.restore());
                assert!(!o.valid());
                assert!(GetPropW(h, w!("Lattide.CornerMask.1")).is_null());
                assert_eq!(rect(h), Some(expected));
            }
            DestroyWindow(h);
        }
    }

    #[test]
    fn frameless_client_suppresses_and_restores_nc_rendering() {
        unsafe extern "system" fn zero_nc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if msg == WM_NCCALCSIZE {
                return 0;
            }
            unsafe { DefWindowProcW(h, msg, w, l) }
        }
        unsafe {
            let instance = GetModuleHandleW(null());
            let class = w!("Lattide.FramelessNcTest");
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(zero_nc),
                ..Default::default()
            });
            let frameless = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                class,
                null(),
                WS_OVERLAPPEDWINDOW,
                -2000,
                -2000,
                320,
                220,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            let framed = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_OVERLAPPEDWINDOW,
                -2000,
                -2000,
                320,
                220,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            assert!(!frameless.is_null() && !framed.is_null());
            assert_ne!(
                SetWindowPos(
                    frameless,
                    HWND_BOTTOM,
                    -2000,
                    -2000,
                    320,
                    220,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                ),
                0
            );
            assert_ne!(
                SetWindowPos(
                    framed,
                    HWND_BOTTOM,
                    -2000,
                    -2000,
                    320,
                    220,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW
                ),
                0
            );
            for _ in 0..6 {
                pump();
                DwmFlush();
            }
            assert!(frameless_client(frameless));
            assert!(!frameless_client(framed));

            let o_framed = Original {
                id: framed as usize,
                pid: pid(framed),
                cookie: 1,
                ..Default::default()
            };
            o_framed.suppress_nc_rendering();
            assert!(GetPropW(framed, NC_FRAME).is_null());

            let o_frameless = Original {
                id: frameless as usize,
                pid: pid(frameless),
                cookie: 1,
                ..Default::default()
            };
            let before = attr(frameless, DWMWA_NCRENDERING_ENABLED);
            o_frameless.suppress_nc_rendering();
            if before == Some(1) {
                for _ in 0..6 {
                    pump();
                    DwmFlush();
                }
                assert_eq!(GetPropW(frameless, NC_FRAME) as usize, 1);
                assert_eq!(attr(frameless, DWMWA_NCRENDERING_ENABLED), Some(0));
                assert!(o_frameless.restore_frame());
                assert!(GetPropW(frameless, NC_FRAME).is_null());
                for _ in 0..6 {
                    pump();
                    DwmFlush();
                }
                assert_eq!(attr(frameless, DWMWA_NCRENDERING_ENABLED), Some(1));
            }
            DestroyWindow(framed);
            DestroyWindow(frameless);
            UnregisterClassW(class, instance);
        }
    }
}
