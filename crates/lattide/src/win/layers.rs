use super::*;
use guard::Original;
use windows_sys::Win32::UI::Accessibility::NotifyWinEvent;
const CLASS: *const u16 = w!("Lattide.Surface");
struct Surface(HWND, std::cell::Cell<[i32; 3]>);
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
impl Surface {
    fn new(dim: bool) -> Result<Self, String> {
        unsafe {
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: CLASS,
                hbrBackground: GetStockObject(BLACK_BRUSH) as _,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let style = WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW
                | WS_EX_TRANSPARENT
                | if dim { WS_EX_LAYERED } else { 0 };
            let h = CreateWindowExW(
                style,
                CLASS,
                null(),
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
                return Err(last());
            }
            let window = Self(h, Default::default());
            if !dim {
                let m = MARGINS {
                    cxLeftWidth: -1,
                    cxRightWidth: -1,
                    cyTopHeight: -1,
                    cyBottomHeight: -1,
                };
                if DwmExtendFrameIntoClientArea(h, &m) < 0 {
                    return Err("DWM frame".into());
                }
            }
            Ok(window)
        }
    }
    fn clip(&self, w: i32, h: i32, r: i32) -> bool {
        if r == 0 || self.1.get() == [w, h, r] {
            return true;
        }
        unsafe {
            let region = corners::band_mask([0, 0, w, h], r);
            if region.is_null() {
                return false;
            }
            if SetWindowRgn(self.0, region, 0) == 0 {
                DeleteObject(region);
                return false;
            }
        }
        self.1.set([w, h, r]);
        true
    }
    fn place(&self, after: HWND, [x, y, w, h]: Rect) -> bool {
        unsafe {
            SetWindowPos(
                self.0,
                after,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            ) != 0
        }
    }
}
// DWM draws backdrop material across the HWND bounds even when GetWindowRgn
// confirms a rounded clip. Use disjoint rectangles. Their outermost pixel
// centers stay within the opaque part of our two-pixel outline.
pub(super) fn backdrop_bands([x, y, w, h]: Rect, radius: i32) -> Vec<Rect> {
    let r = radius.min(w / 2).min(h / 2).max(0);
    let inset = |row: i32, extra: f32| {
        let dy = (r - row) as f32 - 0.5;
        let limit = r as f32 + extra;
        (r as f32 - (limit * limit - dy * dy).max(0.).sqrt() - 0.5)
            .ceil()
            .max(0.) as i32
    };
    let mut bands = Vec::with_capacity(9);
    let mut top = 0;
    while top < r {
        // The 2 px stroke is fully opaque at distances [r+0.5, r+1.5].
        // Cover every partially transparent inner pixel; never place an
        // application or glass pixel under the outer antialiasing ramp.
        let dx = inset(top, 1.5);
        if dx == 0 {
            break;
        }
        let mut next = top + 1;
        while next < r && inset(next, 0.5) >= dx {
            next += 1
        }
        bands.push([x + dx, y + top, w - 2 * dx, next - top]);
        bands.push([x + dx, y + h - next, w - 2 * dx, next - top]);
        top = next;
    }
    if h > 2 * top {
        bands.insert(0, [x, y + top, w, h - 2 * top]);
    }
    bands
}
#[derive(Default)]
pub struct Layers {
    material_kind: Backdrop,
    radius: i32,
    glass: Vec<Surface>,
    shade: Option<Surface>,
    ring: Option<Ring>,
}
struct Ring {
    surface: Surface,
    painted: Option<([i32; 2], u32)>,
}
impl Ring {
    fn create() -> Option<Self> {
        Some(Self {
            surface: Surface::new(true).ok()?,
            painted: None,
        })
    }
    fn paint(&self, [w, h]: [i32; 2], radius: i32, color: u32) -> bool {
        if w < 5 || h < 5 || i64::from(w) * i64::from(h) > 16_777_216 {
            return false;
        }
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return false;
            }
            let mut bits = null_mut();
            let dib = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.is_null() {
                DeleteDC(dc);
                return false;
            }
            let old = SelectObject(dc, dib);
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
            lattide_visual_effects::border::outline(
                pixels,
                w as usize,
                h as usize,
                radius as usize,
                color,
            );
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let ok = UpdateLayeredWindow(
                self.surface.0,
                null_mut(),
                null(),
                &SIZE { cx: w, cy: h },
                dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) != 0;
            SelectObject(dc, old);
            DeleteObject(dib);
            DeleteDC(dc);
            ok
        }
    }
    fn place(&mut self, h: HWND, [x, y, w, height]: Rect, radius: i32, color: u32) -> bool {
        let size = [w + 4, height + 4];
        if self.painted != Some((size, color)) {
            if !self.paint(size, radius, color) {
                return false;
            }
            self.painted = Some((size, color));
        }
        unsafe {
            let mut prev = GetWindow(h, GW_HWNDPREV);
            if prev == self.surface.0 {
                prev = GetWindow(prev, GW_HWNDPREV);
            }
            if !prev.is_null() && ex(prev) & WS_EX_TOPMOST != 0 {
                prev = HWND_TOP;
            }
            self.surface.place(prev, [x - 2, y - 2, size[0], size[1]])
        }
    }
}
impl Layers {
    pub fn ring(&self) -> Option<HWND> {
        self.ring.as_ref().map(|r| r.surface.0)
    }
    fn outline(&mut self, h: HWND, color: Option<u32>, area: Rect) {
        let Some(color) = color else {
            self.ring = None;
            return;
        };
        if self.ring.is_none() {
            self.ring = Ring::create();
        }
        if let Some(r) = &mut self.ring
            && !r.place(h, area, self.radius, color)
        {
            self.ring = None;
        }
    }
    pub fn handles(&self) -> (Option<HWND>, Option<HWND>) {
        (
            self.glass.first().map(|s| s.0),
            self.shade.as_ref().map(|s| s.0),
        )
    }
    pub(super) fn header_material(
        &mut self,
        hwnd: HWND,
        backdrop: Backdrop,
        area: Rect,
        radius: i32,
    ) -> bool {
        self.radius = radius;
        if !self.material(hwnd, backdrop, area) {
            self.glass.clear();
            return false;
        }
        true
    }
    fn material(&mut self, h: HWND, b: Backdrop, r: Rect) -> bool {
        if self.material_kind != b {
            self.glass.clear();
            self.material_kind = b;
        }
        let value = match b {
            Backdrop::Off => return true,
            Backdrop::Mica => DWMSBT_MAINWINDOW,
            Backdrop::Acrylic => DWMSBT_TRANSIENTWINDOW,
        } as u32;
        let mut after = h;
        let mut count = 0;
        for band in backdrop_bands(r, self.radius) {
            if self.glass.len() == count {
                let Ok(s) = Surface::new(false) else {
                    return false;
                };
                if !(b == Backdrop::Acrylic && acrylic::enable(s.0))
                    && !set_attr(s.0, DWMWA_SYSTEMBACKDROP_TYPE, value)
                {
                    return false;
                }
                self.glass.push(s);
            }
            let s = &self.glass[count];
            if (rect(s.0) != Some(band)
                || unsafe { GetWindow(s.0, GW_HWNDPREV) != after || IsWindowVisible(s.0) == 0 })
                && !s.place(after, band)
            {
                return false;
            }
            after = s.0;
            count += 1;
        }
        self.glass.truncate(count);
        true
    }
    fn veil(&mut self, h: HWND, a: u8, [x, y, w, height]: Rect) -> bool {
        if a == 0 {
            self.shade = None;
            return true;
        }
        if self.shade.is_none() {
            self.shade = Surface::new(true).ok();
        }
        let Some(s) = &self.shade else { return false };
        unsafe {
            if SetLayeredWindowAttributes(s.0, 0, a, LWA_ALPHA) == 0 {
                return false;
            }
            let mut prev = GetWindow(h, GW_HWNDPREV);
            if prev == s.0 {
                prev = GetWindow(prev, GW_HWNDPREV);
            }
            if !prev.is_null() && ex(prev) & WS_EX_TOPMOST != 0 {
                prev = HWND_TOP;
            }
            s.clip(w - 2, height - 2, (self.radius - 1).max(0))
                && s.place(prev, [x + 1, y + 1, (w - 2).max(1), (height - 2).max(1)])
        }
    }
}

#[derive(Clone, Copy)]
enum Reveal {
    Idle,
    Deferred,
    Waiting(Instant),
}

pub struct Client {
    pub original: Original,
    pub name: String,
    pub caps: Capabilities,
    pub layers: Layers,
    animation: Transition,
    last: Frame,
    border: Option<u32>,
    corner: Option<u32>,
    caption_host: bool,
    preserve_caption: bool,
    native_corners: bool,
    resumed_at: Option<Instant>,
    reconnect_dpi: Option<u32>,
    hidden: bool,
    reveal: Reveal,
    settling: Option<Instant>,
    stack_limit: Option<(Instant, i32)>,
}
impl Client {
    pub fn new(o: Original, name: String) -> Self {
        let frame = Frame {
            rect: o.rect,
            alpha: 255,
            veil: 0,
        };
        let caps = Capabilities {
            opacity: !o.layered,
            border: true,
            backdrop: true,
            dim: true,
            motion: true,
        };

        Self {
            original: o,
            name,
            caps,
            layers: Layers::default(),
            animation: Transition::new(Instant::now(), frame, frame, 0),
            last: frame,
            border: o.border,
            corner: o.corner,
            caption_host: has_caption_host(o.id as HWND),
            preserve_caption: false,
            native_corners: o.layered,
            resumed_at: None,
            reconnect_dpi: None,
            hidden: false,
            reveal: Reveal::Idle,
            settling: None,
            stack_limit: None,
        }
    }
    // Cache per managed window, never per executable or reused HWND.
    pub fn stack_minimum(&mut self, now: Instant) -> i32 {
        if let Some((until, height)) = self.stack_limit
            && now < until
        {
            return height;
        }
        let (height, ttl) = match minimum_height(self.original.id as HWND) {
            Some(height) => (height, Duration::from_secs(5)),
            None => (
                self.stack_limit.map_or(1, |(_, h)| h),
                Duration::from_millis(500),
            ),
        };
        self.stack_limit = Some((now + ttl, height));
        height
    }
    pub fn tick(&mut self, now: Instant, plan: Plan, hidden: bool, refresh: bool) -> bool {
        self.render(now, plan, hidden, refresh, false)
    }
    pub fn render(
        &mut self,
        now: Instant,
        mut plan: Plan,
        hidden: bool,
        refresh: bool,
        offscreen: bool,
    ) -> bool {
        let o = self.original;
        if !o.valid() {
            return false;
        }
        let h = o.id as HWND;
        let preserve_caption = match plan.caption_compat {
            CaptionCompat::Off => false,
            CaptionCompat::Force => true,
            CaptionCompat::Auto => {
                if !self.caption_host && refresh {
                    self.caption_host = has_caption_host(h);
                }
                self.caption_host
            }
        };
        // SetWindowRgn can disable DWM caption rendering by itself. Clear the
        // old region and material on hot reload before changing strategy.
        if preserve_caption && plan.border.is_some() {
            plan.radius = 8;
        }
        if self.preserve_caption != preserve_caption {
            self.suspend();
            self.preserve_caption = preserve_caption;
            self.native_corners = o.layered || self.preserve_caption;
        }
        if hidden {
            let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
            plan.frame.rect[0] = left - plan.frame.rect[2] - 256;
            plan.ms = 0;
            plan.frame.veil = 0;
            plan.backdrop = Backdrop::Off;
        }
        if self.hidden != hidden {
            // Never sweep parked clients over adjacent displays.
            plan.ms = 0;
            self.hidden = hidden;
        }
        if hidden || offscreen {
            self.request_reveal();
        } else if matches!(self.reveal, Reveal::Deferred) {
            self.reveal = Reveal::Waiting(now);
        }
        self.animation.redirect(now, plan.frame, plan.ms);
        let f = self.animation.sample(now);
        // A queued move may not yet be visible in GetWindowRect. On a
        // reversal, enqueue the new target even if it matches the live rect.
        let moved = f.rect != self.last.rect;
        let reconnect = !hidden && !offscreen && self.reconnect_dpi.is_some();
        if (moved || refresh || reconnect)
            && let Some(actual) = rect(h)
        {
            // Windows can restore a minimized HWND directly to the original
            // pixels and DPI while its embedded view still uses the fallback
            // scale. Only force a size event when layout won't provide one.
            let reflow = if reconnect {
                self.reconnect_dpi.take().filter(|&dpi| {
                    actual == plan.frame.rect
                        && actual == f.rect
                        && unsafe {
                            GetDpiForWindow(h) == dpi
                                && GetAwarenessFromDpiAwarenessContext(
                                    GetWindowDpiAwarenessContext(h),
                                ) == DPI_AWARENESS_PER_MONITOR_AWARE
                        }
                })
            } else {
                None
            };
            if reflow.is_some() || f.rect[2..] != actual[2..] {
                corners::clear(h);
            }
            if let Some(dpi) = reflow {
                // Queue both moves together, without activation or a timer.
                let mut smaller = actual;
                smaller[3] -= ((4 * dpi + 48) / 96) as i32;
                if smaller[3] > 0 && position(h, smaller) {
                    self.settling = Some(now);
                }
            }
            if reflow.is_some() || moved || actual != f.rect {
                position(h, f.rect);
            }
        }
        if self.caps.opacity && f.alpha != self.last.alpha && !opacity(h, f.alpha) {
            self.caps.opacity = false;
            self.caps.backdrop = false;
            eprintln!("{} · opacity unavailable", self.name);
        }
        if refresh && !hidden && !offscreen && plan.border.is_some() && plan.radius >= 2 {
            self.retry_corners_after_resume(now);
        }
        let mut radius = effective_radius(h, &plan, self.native_corners);
        if !self.native_corners && radius >= 2 && plan.border.is_some() {
            if !hidden && !offscreen && (refresh || self.layers.radius != radius) {
                o.suppress_backdrop();
            }
        } else {
            o.restore_frame();
        }
        if self.layers.radius != radius {
            self.layers = Layers {
                radius,
                ..Default::default()
            };
        }
        self.sync_corner(h, &plan, radius, refresh);
        if let Some(original) = o.border
            && let Some(color) = plan
                .border
                .map(|color| if radius > 0 { DWMWA_COLOR_NONE } else { color })
                .or(o.border)
            && (self.border != Some(color) || (refresh && color != original))
        {
            if set_attr(h, DWMWA_BORDER_COLOR, color) {
                self.border = Some(color)
            } else {
                self.border = None;
            }
        }
        // Do not recreate glass at the old drag endpoint while a cross-thread
        // SetWindowPos is still in flight. Bound the wait for apps with size limits.
        let settling = self.settling.is_some();
        if let Some(start) = self.settling {
            if (f.rect != plan.frame.rect || rect(h) != Some(f.rect))
                && start.elapsed() < Duration::from_millis(500)
            {
                self.last = f;
                return true;
            }
            self.settling = None;
        }
        // SWP_ASYNCWINDOWPOS can return before the selected tab has left
        // its parking position. Do not compose over the old rectangle or
        // spend the repaint while the client is still occluded.
        if let Reveal::Waiting(start) = self.reveal
            && unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONULL).is_null() }
        {
            self.last = f;
            // Slow clients are checked by the regular refresh after this.
            return f != plan.frame
                || now.saturating_duration_since(start) < Duration::from_millis(250);
        }
        if offscreen && f == plan.frame {
            self.layers = Layers::default();
        } else if refresh
            || matches!(self.reveal, Reveal::Waiting(_))
            || settling
            || f != self.last
            || hidden
            || (plan.backdrop == Backdrop::Off) != self.layers.glass.is_empty()
        {
            let area = visible_bounds(h).unwrap_or(f.rect);
            if !hidden
                && !offscreen
                && !self.native_corners
                && f.rect[2..] == plan.frame.rect[2..]
                // A cross-thread resize may still expose the old, shorter tile.
                && rect(h).is_some_and(|actual| actual[2..] == f.rect[2..])
            {
                let nc_suppressed =
                    radius >= 2 && plan.border.is_some() && o.suppress_nc_rendering();
                let updated = if nc_suppressed {
                    corners::replace_after_nc_suppress(h, area, radius)
                } else {
                    corners::update(h, area, radius)
                };
                if !updated && corners::clear(h) {
                    self.native_corners = true;
                    o.restore_frame();
                    radius = effective_radius(h, &plan, true);
                    if self.layers.radius != radius {
                        self.layers = Layers {
                            radius,
                            ..Default::default()
                        };
                    }
                    self.sync_corner(h, &plan, radius, true);
                }
            }
            if !self.caps.backdrop || !self.layers.material(h, plan.backdrop, area) {
                if self.caps.backdrop {
                    eprintln!("{} · backdrop unavailable", self.name);
                }
                self.caps.backdrop = false;
                self.layers.glass.clear();
            }
            self.layers.outline(
                h,
                plan.border.filter(|_| {
                    !hidden && (radius > 0 || o.border.is_none() || self.border.is_none())
                }),
                area,
            );
            if !self.layers.veil(h, f.veil, area) {
                self.caps.dim = false;
                self.layers.shade = None;
            }
        }
        if matches!(self.reveal, Reveal::Waiting(_)) && o.valid() {
            self.reveal = Reveal::Idle;
            // Foreground activation can precede the async move. Chromium may
            // still consider the client occluded and hide its render child.
            // Announce the actual offscreen -> onscreen change before painting.
            unsafe {
                NotifyWinEvent(
                    EVENT_OBJECT_STATECHANGE,
                    h,
                    OBJID_WINDOW,
                    CHILDID_SELF as i32,
                );
                RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
        }
        self.last = f;
        f != plan.frame
    }
    fn sync_corner(&mut self, h: HWND, plan: &Plan, radius: i32, refresh: bool) {
        if let Some(original) = self.original.corner {
            let desired = if plan.border.is_none() {
                original
            } else if !self.native_corners || radius == 0 {
                // DWM can draw its small frame outside a custom region even
                // when the region is correct. Only one owner draws the curve.
                DWMWCP_DONOTROUND as u32
            } else if plan.radius <= 4 {
                DWMWCP_ROUNDSMALL as u32
            } else {
                DWMWCP_ROUND as u32
            };
            if (self.corner != Some(desired)
                || (refresh
                    && desired != original
                    && attr(h, DWMWA_WINDOW_CORNER_PREFERENCE).is_some_and(|v| v != desired)))
                && set_attr(h, DWMWA_WINDOW_CORNER_PREFERENCE, desired)
            {
                self.corner = Some(desired)
            }
        }
    }
}
fn effective_radius(h: HWND, plan: &Plan, native_corners: bool) -> i32 {
    if native_corners && plan.radius > 0 {
        let logical = if plan.radius <= 4 { 4 } else { 8 };
        let dpi = unsafe { GetDpiForWindow(h) }.max(96);
        ((logical * dpi + 48) / 96) as i32
    } else {
        i32::from(plan.radius)
    }
}
fn visible_bounds(h: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe {
        (DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS as _,
            (&mut r as *mut RECT).cast(),
            size_of::<RECT>() as _,
        ) >= 0)
            .then_some([r.left, r.top, r.right - r.left, r.bottom - r.top])
    }
}

impl Client {
    pub fn request_reveal(&mut self) {
        self.reveal = Reveal::Deferred;
    }

    pub fn display_reconnected(&mut self, from: i32, to: i32) {
        self.desktop_resumed(Instant::now());
        self.reconnect_dpi = (from != to).then_some(to as u32);
    }

    pub fn desktop_resumed(&mut self, now: Instant) {
        self.reconnect_dpi = None;
        self.suspend();
        self.settling = None;
        self.request_reveal();
        if !self.original.layered && !self.preserve_caption {
            self.resumed_at = Some(now);
        }
    }

    // A compositor can discard our region during desktop reconstruction.
    // Retry once after settling, never on every refresh or over an app mask.
    fn retry_corners_after_resume(&mut self, now: Instant) {
        let Some(start) = self.resumed_at else { return };
        let age = now.saturating_duration_since(start);
        if age < Duration::from_secs(1) {
            return;
        }
        self.resumed_at = None;
        if age <= Duration::from_secs(3)
            && self.native_corners
            && corners::can_suppress(self.original.id as HWND)
        {
            self.native_corners = false;
        }
    }

    // A fullscreen or maximized app owns its geometry. Only undo our composition.
    pub fn suspend(&mut self) {
        self.stack_limit = None;
        self.resumed_at = None;
        self.layers = Layers::default();
        let h = self.original.id as HWND;
        corners::clear(h);
        self.original.restore_frame();
        if !self.original.layered && self.last.alpha != 255 {
            opacity(h, 255);
        }
        if let Some(color) = self.original.border
            && self.border != Some(color)
        {
            set_attr(h, DWMWA_BORDER_COLOR, color);
        }
        if let Some(v) = self.original.corner
            && self.corner != Some(v)
        {
            set_attr(h, DWMWA_WINDOW_CORNER_PREFERENCE, v);
        }
        self.corner = self.original.corner;
        self.border = self.original.border;
        self.last.alpha = 255;
        self.last.veil = 0;
        self.hidden = false;
        if matches!(self.reveal, Reveal::Waiting(_)) {
            self.request_reveal();
        }
        self.animation = Transition::new(Instant::now(), self.last, self.last, 0);
    }
}
impl Client {
    pub fn transition_ms(&self, next: Frame, c: &Config, fallback: u16) -> u16 {
        if self.animation.target == next {
            // A zero focus duration must not finish an in-flight scroll on the next frame.
            return fallback.max(1);
        }
        let rect = next.rect;
        let old = self.animation.target.rect;
        let duration = if rect[2..] != old[2..] {
            c.resize_ms
        } else if rect[..2] != old[..2] {
            c.scroll_ms
        } else {
            c.focus_ms
        };
        duration.unwrap_or(fallback)
    }
    // Keep column controls behind the entire client stack, including its glass.
    pub fn stack_bottom(&self) -> HWND {
        self.layers
            .glass
            .last()
            .map_or(self.original.id as HWND, |s| s.0)
    }
    pub fn bounds(&self) -> Rect {
        self.last.rect
    }
    pub fn finish_drag(&mut self, r: Rect) {
        self.settling = Some(Instant::now());
        self.last.rect = r;
        self.animation = Transition::new(Instant::now(), self.last, self.last, 0);
    }
    pub fn observe(&mut self, r: Rect) {
        self.last.rect = r;
    }
}

/// Both surfaces are click-through, and are destroyed with the current target.
pub(super) struct DropHint {
    _outline: Ring,
    _label: Surface,
}
impl DropHint {
    pub(super) fn show(
        area: Rect,
        mode: lattide_workspace::DropMode,
        theme: lattide_config::Appearance,
        dpi: i32,
    ) -> Option<Self> {
        let [x, y, w, h] = area;
        let scale = |n| (n * dpi + 48) / 96;
        let colors = lattide_desktop_shell::bar_palette(theme);
        let accent = colors.accent.swap_bytes() >> 8;
        let outline = Ring::create()?;
        if !outline.paint([w, h], scale(8), accent) || !outline.surface.place(HWND_TOPMOST, area) {
            return None;
        }
        let label = Surface::new(true).ok()?;
        if w < scale(80) || h < scale(28) {
            return None;
        }
        let width = scale(222).min(w);
        let height = scale(40).min(h);
        let bounds = [x + (w - width) / 2, y + (h - height) / 2, width, height];
        let tabs = mode == lattide_workspace::DropMode::Tabs;
        let message = match (tabs, width >= scale(210)) {
            (false, true) => "松开上下堆叠   ·   Shift 改为标签",
            (true, true) => "松开合为标签   ·   松开 Shift 堆叠",
            (false, false) => "上下堆叠",
            (true, false) => "合为标签",
        };
        let painted = unsafe {
            lattide_desktop_shell::layered::paint(label.0, bounds, scale(10), 255, |dc| {
                let mut r = RECT {
                    left: 0,
                    top: 0,
                    right: width,
                    bottom: height,
                };
                let bg = CreateSolidBrush(accent);
                FillRect(dc, &r, bg);
                DeleteObject(bg);
                let font = CreateFontW(
                    -scale(13),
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
                    w!("Microsoft YaHei UI"),
                );
                let old = SelectObject(dc, font);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, colors.base.swap_bytes() >> 8);
                DrawTextW(
                    dc,
                    wide(message).as_ptr(),
                    -1,
                    &mut r,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                SelectObject(dc, old);
                DeleteObject(font);
            })
        };
        (painted && label.place(HWND_TOPMOST, bounds)).then_some(Self {
            _outline: outline,
            _label: label,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an isolated Windows desktop"]
    fn restored_tab_repaints_child_once_after_async_move() {
        use std::sync::mpsc;
        use windows_sys::Win32::UI::Accessibility::*;

        thread_local! {
            static CHANGES: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        unsafe extern "system" fn changed(
            _: HWINEVENTHOOK,
            _: u32,
            h: HWND,
            object: i32,
            child: i32,
            _: u32,
            _: u32,
        ) {
            if object == OBJID_WINDOW && child == CHILDID_SELF as i32 {
                CHANGES.with_borrow_mut(|v| v.push(h as usize));
            }
        }
        let (advance, commands) = mpsc::channel();
        let (ready, replies) = mpsc::channel();
        let target = [80, 80, 320, 240];
        let parked = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) } - target[2] - 256;
        // Hold the client's message queue until the manager has requested
        // the move. Clear OS damage so we only measure our explicit redraw.
        let owner = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_POPUP | WS_CLIPCHILDREN | WS_VISIBLE,
                parked,
                target[1],
                target[2],
                target[3],
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let child = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_CHILD | WS_VISIBLE,
                8,
                8,
                100,
                100,
                h,
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!child.is_null());
            assert_ne!(SetPropW(h, w!("Lattide.Restore.1"), 1usize as HANDLE), 0);
            let clean = || {
                pump();
                ValidateRect(h, null());
                ValidateRect(child, null());
            };
            clean();
            ready.send((h as usize, child as usize)).unwrap();
            while commands.recv().is_ok() {
                clean();
                ready.send((h as usize, child as usize)).unwrap();
            }
            DestroyWindow(h);
        });
        let (id, child) = replies.recv_timeout(Duration::from_secs(5)).unwrap();
        let h = id as HWND;
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_STATECHANGE,
                EVENT_OBJECT_STATECHANGE,
                null_mut(),
                Some(changed),
                GetCurrentProcessId(),
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        assert!(!hook.is_null());
        let changes = || {
            // Out-of-context events are queued. A marker on the child
            // lets us drain all prior notifications before counting them.
            unsafe {
                NotifyWinEvent(
                    EVENT_OBJECT_STATECHANGE,
                    child as HWND,
                    OBJID_WINDOW,
                    CHILDID_SELF as i32,
                );
            }
            probe::until("event marker", || {
                CHANGES.with_borrow(|v| v.contains(&child))
            })
            .unwrap();
            CHANGES
                .take()
                .into_iter()
                .filter(|&target| target == id)
                .count()
        };
        let original = Original {
            id,
            pid: pid(h),
            cookie: 1,
            rect: rect(h).unwrap(),
            ..Default::default()
        };
        let mut c = Client::new(original, "tab".into());
        let plan = lattide_visual_effects::Effects {
            enabled: false,
            ..Default::default()
        }
        .plan(target, true, c.caps);
        let dirty = || [id, child].map(|w| unsafe { GetUpdateRect(w as HWND, null_mut(), 0) != 0 });
        let flush = || {
            advance.send(()).unwrap();
            replies.recv_timeout(Duration::from_secs(5)).unwrap();
        };
        let now = Instant::now();
        c.tick(now, plan, true, true);
        assert!(c.tick(now, plan, false, true));
        assert_eq!(rect(h).unwrap()[0], parked);
        assert_eq!(dirty(), [false; 2]);
        assert_eq!(changes(), 0);
        flush();
        assert_eq!(rect(h), Some(target));
        assert!(!c.tick(Instant::now(), plan, false, false));
        assert_eq!(dirty(), [true; 2]);
        assert_eq!(changes(), 1);
        flush();
        c.tick(Instant::now(), plan, false, true);
        assert_eq!(dirty(), [false; 2]);
        assert_eq!(changes(), 0);
        // Reverse a scroll before the asynchronous move completes. A
        // cancelled reveal must not be delivered over the parking area.
        let mut outside = plan;
        outside.frame.rect[0] = parked;
        c.render(now, outside, false, true, true);
        flush();
        assert!(c.tick(now, plan, false, true));
        c.render(now, outside, false, true, true);
        flush();
        assert_eq!(rect(h).unwrap()[0], parked);
        assert_eq!(changes(), 0);
        assert!(c.tick(now, plan, false, true));
        flush();
        c.tick(now, plan, false, false);
        assert_eq!(dirty(), [true; 2]);
        assert_eq!(changes(), 1);
        flush();
        c.desktop_resumed(now);
        c.tick(now, plan, true, true);
        flush();
        assert_eq!(changes(), 0);
        assert!(c.tick(now, plan, false, true));
        flush();
        c.tick(now, plan, false, false);
        assert_eq!(dirty(), [true; 2]);
        assert_eq!(changes(), 1);
        flush();
        c.desktop_resumed(now);
        c.tick(now, plan, false, true);
        c.tick(now, plan, false, true);
        assert_eq!(dirty(), [true; 2]);
        assert_eq!(changes(), 1);
        unsafe { UnhookWinEvent(hook) };
        drop(advance);
        owner.join().unwrap();
    }

    #[test]
    fn resume_retries_transient_corner_loss_once_without_overwriting_app_regions() {
        unsafe {
            let h = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                300,
                200,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let o = Original {
                id: h as usize,
                pid: pid(h),
                cookie: 1,
                ..Default::default()
            };
            assert_ne!(SetPropW(h, w!("Lattide.Restore.1"), 1usize as HANDLE), 0);
            let mut c = Client::new(o, "resume-test".into());
            let now = Instant::now();
            let settled = now + Duration::from_secs(1);
            let area = rect(h).unwrap();
            c.desktop_resumed(now);
            assert!(corners::update(h, area, 24));
            assert_ne!(SetWindowRgn(h, null_mut(), 0), 0);
            assert!(!corners::update(h, area, 24));
            c.native_corners = true;
            c.retry_corners_after_resume(now);
            assert!(c.native_corners);
            c.retry_corners_after_resume(settled);
            assert!(!c.native_corners);
            assert!(corners::update(h, area, 24));
            assert!(corners::clear(h));
            c.native_corners = true;
            c.retry_corners_after_resume(settled);
            assert!(c.native_corners);
            c.desktop_resumed(now);
            assert_ne!(SetWindowRgn(h, CreateRectRgn(2, 2, 150, 100), 0), 0);
            c.retry_corners_after_resume(settled);
            assert!(c.native_corners);
            assert!(!corners::can_suppress(h));
            assert_ne!(SetWindowRgn(h, null_mut(), 0), 0);
            c.desktop_resumed(now);
            c.retry_corners_after_resume(now + Duration::from_secs(4));
            assert!(c.native_corners);
            c.original.layered = true;
            c.desktop_resumed(now);
            c.retry_corners_after_resume(settled);
            assert!(c.native_corners);
            DestroyWindow(h);
        }
    }
    #[test]
    #[ignore = "requires an interactive Windows desktop, run serially"]
    fn large_corner_resource_cycles() {
        let target = Surface::new(true).unwrap();
        let h = target.0;
        let left = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) } - 600;
        let counts = || unsafe {
            pump();
            DwmFlush();
            let p = GetCurrentProcess();
            let mut handles = 0;
            assert_ne!(GetProcessHandleCount(p, &mut handles), 0);
            [
                handles,
                GetGuiResources(p, GR_GDIOBJECTS),
                GetGuiResources(p, GR_USEROBJECTS),
            ]
        };
        let cycle = |i| {
            let mut layers = Layers {
                radius: if i % 2 == 0 { 25 } else { 32 },
                ..Default::default()
            };
            for (kind, width) in [(Backdrop::Mica, 300), (Backdrop::Acrylic, 340)] {
                let area = [left, 100, width, 180];
                assert!(target.place(HWND_BOTTOM, area));
                assert!(corners::update(h, area, layers.radius));
                assert!(layers.material(h, kind, area));
                assert_eq!(
                    layers.glass.len(),
                    backdrop_bands(area, layers.radius).len()
                );
                layers.outline(h, Some(0xccda76), area);
                assert!(layers.ring().is_some());
                assert!(layers.veil(h, 36, area));
            }
            assert!(corners::clear(h));
            drop(layers);
            pump();
        };
        for i in 0..10 {
            cycle(i);
        }
        let baseline = counts();
        for batch in 1..=4 {
            for i in 0..50 {
                cycle(i);
            }
            let after = counts();
            println!(
                "{} large-radius cycles [handles,GDI,USER] {baseline:?} -> {after:?}",
                batch * 50
            );
            assert_eq!(&baseline[1..], &after[1..]);
            assert!(after[0] <= baseline[0] + 2);
        }
    }
    #[test]
    fn bands_cover_each_row_once() {
        for radius in 0..=32 {
            for (w, h) in [(1, 1), (4, 13), (27, 19), (200, 123)] {
                let bands = backdrop_bands([-15, 32, w, h], radius);
                let r = radius.min(w / 2).min(h / 2);
                for row in 0..h {
                    let mut hits = 0;
                    for &[x, y, width, height] in &bands {
                        assert!(
                            width > 0 && height > 0 && x >= -15 && y >= 32 && y + height <= h + 32
                        );
                        assert_eq!(2 * (x + 15) + width, w);
                        if (y..y + height).contains(&(row + 32)) {
                            hits += 1;
                            let dy = (r - row.min(h - 1 - row)) as f32 - 0.5;
                            let dx = (r - (x + 15)) as f32 - 0.5;
                            if dy > 0. && dx > 0. {
                                assert!(dx.hypot(dy) <= r as f32 + 1.501);
                            }
                        }
                    }
                    assert_eq!(hits, 1);
                }
            }
        }
    }
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn composite_corners() {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let class = w!("Lattide.CornerFixture");
            let instance = GetModuleHandleW(null());
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(DefWindowProcW),
                hbrBackground: GetStockObject(WHITE_BRUSH) as _,
                ..Default::default()
            });
            let base = Surface(
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    null(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                ),
                Default::default(),
            );
            assert!(base.place(HWND_TOPMOST, [200, 200, 240, 200]));
            let target = Surface::new(true).unwrap();
            let area = [240, 240, 160, 120];
            assert_ne!(SetLayeredWindowAttributes(target.0, 0, 240, LWA_ALPHA), 0);
            assert!(target.place(HWND_TOPMOST, area));
            let read = || {
                for _ in 0..8 {
                    pump();
                    DwmFlush();
                }
                assert_eq!(WindowFromPoint(POINT { x: 218, y: 218 }), base.0);
                let dc = GetDC(null_mut());
                let values = [
                    (0, 0),
                    (1, 1),
                    (2, 1),
                    (159, 0),
                    (0, 119),
                    (159, 119),
                    (80, -1),
                    (80, 40),
                    (-3, -3),
                ]
                .map(|(x, y)| GetPixel(dc, 240 + x, 240 + y));
                ReleaseDC(null_mut(), dc);
                values
            };
            for radius in [8, 14, 19, 24, 25, 32] {
                assert!(corners::update(target.0, area, radius));
                let mut layers = Layers {
                    radius,
                    ..Default::default()
                };
                let plain = read();
                let check = |values: [u32; 9]| {
                    assert_eq!(values[8], 0xffffff);
                    for (i, &color) in values[..6].iter().enumerate() {
                        if radius == 8 && matches!(i, 1 | 2) {
                            continue;
                        }
                        assert_eq!(color, values[8], "radius {radius}");
                    }
                };
                check(plain);
                layers.outline(target.0, Some(0xccda76), area);
                let raise = |h| {
                    assert_ne!(
                        SetWindowPos(
                            h,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
                        ),
                        0
                    )
                };
                raise(layers.ring().unwrap());
                let ring = read();
                // On white, a missing black client pixel at the inner edge
                // of the ring shows up as an isolated bright red component.
                let dc = GetDC(null_mut());
                for y in 0..radius {
                    for x in 0..radius {
                        let d = ((radius - x) as f32 - 0.5).hypot((radius - y) as f32 - 0.5);
                        if (radius as f32 - 1.0..radius as f32 + 0.5).contains(&d) {
                            let red = GetPixel(dc, 240 + x, 240 + y) & 255;
                            assert!(red <= 0x76 + 3, "inner seam r={radius} ({x},{y}) red={red}");
                        }
                    }
                }
                ReleaseDC(null_mut(), dc);
                assert_ne!(ring[6], plain[6]);
                check(ring);
                assert!(layers.veil(target.0, 36, area));
                raise(layers.handles().1.unwrap());
                let veil = read();
                check(veil);
                assert!(veil[7] < ring[7]);
                for material in [Backdrop::Mica, Backdrop::Acrylic] {
                    assert!(layers.material(target.0, material, area));
                    let result = read();
                    check(result);
                    println!(
                        "PASS {material:?} radius={radius} bands={} exposed corners match background",
                        layers.glass.len()
                    );
                }
            }
        }
    }
    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn framed_corners() {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let instance = GetModuleHandleW(null());
            let class = w!("Lattide.FrameFixture");
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                lpfnWndProc: Some(DefWindowProcW),
                hbrBackground: GetStockObject(WHITE_BRUSH) as _,
                ..Default::default()
            });
            let make = |style| {
                Surface(
                    CreateWindowExW(
                        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                        class,
                        null(),
                        style,
                        0,
                        0,
                        1,
                        1,
                        null_mut(),
                        null_mut(),
                        instance,
                        null(),
                    ),
                    Default::default(),
                )
            };
            let base = make(WS_POPUP);
            let target = make(WS_OVERLAPPEDWINDOW);
            let h = target.0;
            assert!(base.place(HWND_TOPMOST, [400, 300, 400, 260]));
            assert!(target.place(HWND_TOPMOST, [450, 350, 280, 160]));
            assert!(opacity(h, 245));
            assert!(set_attr(
                h,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                DWMWCP_ROUND as u32
            ));
            // Force a distinct system accent even on desktops where accent
            // borders are disabled. Only this disposable fixture is changed.
            assert!(set_attr(h, DWMWA_BORDER_COLOR, 0x0000ff));
            let sample = || {
                for _ in 0..10 {
                    pump();
                    DwmFlush();
                }
                let [x, y, ..] = visible_bounds(h).unwrap();
                assert_eq!(WindowFromPoint(POINT { x: 410, y: 310 }), base.0);
                let dc = GetDC(null_mut());
                let colors = [
                    (0, 0),
                    (1, 1),
                    (8, 0),
                    (9, 1),
                    (7, 0),
                    (0, 8),
                    (1, 9),
                    (2, 7),
                    (3, 6),
                    (6, 2),
                    (13, 0),
                    (-3, -3),
                ]
                .map(|(u, v)| GetPixel(dc, x + u, y + v));
                ReleaseDC(null_mut(), dc);
                colors
            };
            let _ = sample();
            assert!(corners::update(h, visible_bounds(h).unwrap(), 25));
            let before = sample();
            assert!(set_attr(
                h,
                DWMWA_SYSTEMBACKDROP_TYPE,
                DWMSBT_MAINWINDOW as u32
            ));
            let tag = w!("Lattide.Restore.1");
            assert_ne!(SetPropW(h, tag, 1usize as HANDLE), 0);
            let corner = attr(h, DWMWA_WINDOW_CORNER_PREFERENCE);
            let o = Original {
                id: h as usize,
                pid: pid(h),
                rect: rect(h).unwrap(),
                border: original_border(h, corner),
                corner,
                backdrop: Some(DWMSBT_MAINWINDOW as u32),
                cookie: 1,
                ..Default::default()
            };
            assert!(o.border.is_some());
            let mut c = Client::new(o, "frame-test".into());
            let mut effects = lattide_visual_effects::Effects {
                active: 96,
                corner_radius: 25,
                animation_ms: 0,
                ..Default::default()
            };
            let render = |c: &mut Client, e: &lattide_visual_effects::Effects| {
                let plan = e.plan(o.rect, true, c.caps);
                c.tick(Instant::now(), plan, false, true);
            };
            for radius in [25, 19, 32] {
                effects.corner_radius = radius;
                render(&mut c, &effects);
                let _ = sample();
                render(&mut c, &effects);
                // Both the target and the plate are topmost in this fixture.
                // Put the ring above them as in composite_corners, otherwise
                // the sample only measures the unoutlined native region.
                assert_ne!(
                    SetWindowPos(
                        c.layers.ring().unwrap(),
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE
                    ),
                    0
                );
                let result = sample();
                assert_eq!(
                    attr(h, DWMWA_WINDOW_CORNER_PREFERENCE),
                    Some(DWMWCP_DONOTROUND as u32)
                );
                assert_eq!(attr(h, DWMWA_SYSTEMBACKDROP_TYPE), Some(DWMSBT_NONE as u32));
                assert_eq!(c.border, Some(DWMWA_COLOR_NONE));
                if attr(h, DWMWA_BORDER_COLOR).is_some() {
                    assert_eq!(attr(h, DWMWA_BORDER_COLOR), Some(DWMWA_COLOR_NONE));
                }
                assert_eq!(c.layers.radius, i32::from(radius));
                assert_eq!(
                    (GetPropW(h, w!("Lattide.CornerMask.1")) as usize >> 56) & 63,
                    radius as usize
                );
                // These samples cross the native 8px arc, outside the app.
                // The Lattide outline may cover the points nearest the large arc.
                for (idx, &v) in result[..10].iter().enumerate() {
                    assert!(
                        v == 0xffffff || ((v & 255) < ((v >> 8) & 255)),
                        "unexpected frame pixel {idx}={v:06x} at radius {radius}"
                    );
                }
                println!(
                    "PASS framed radius {radius}, original system edge {:06x}, custom {:06x}",
                    before[2], result[2]
                );
            }
            c.suspend();
            assert_eq!(c.border, o.border);
            if attr(h, DWMWA_BORDER_COLOR).is_some() {
                assert_eq!(attr(h, DWMWA_BORDER_COLOR), o.border);
            }
            assert_eq!(attr(h, DWMWA_WINDOW_CORNER_PREFERENCE), o.corner);
            assert_eq!(attr(h, DWMWA_SYSTEMBACKDROP_TYPE), o.backdrop);
            render(&mut c, &effects);
            effects.enabled = false;
            render(&mut c, &effects);
            assert_eq!(attr(h, DWMWA_WINDOW_CORNER_PREFERENCE), o.corner);
            assert_eq!(attr(h, DWMWA_SYSTEMBACKDROP_TYPE), o.backdrop);
            RemovePropW(h, tag);
        }
    }

    #[test]
    fn native_corner_fallback_updates_radius_and_preference_immediately() {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_OVERLAPPEDWINDOW,
                -2000,
                -2000,
                400,
                300,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let tag = w!("Lattide.Restore.1");
            assert_ne!(SetPropW(h, tag, 1usize as HANDLE), 0);
            let corner = attr(h, DWMWA_WINDOW_CORNER_PREFERENCE);
            let o = Original {
                id: h as usize,
                pid: pid(h),
                rect: rect(h).unwrap(),
                border: original_border(h, corner),
                corner,
                backdrop: attr(h, DWMWA_SYSTEMBACKDROP_TYPE),
                cookie: 1,
                layered: false,
            };
            let mut c = Client::new(o, "fallback-test".into());
            let effects = lattide_visual_effects::Effects {
                corner_radius: 24,
                animation_ms: 0,
                ..Default::default()
            };
            let plan = effects.plan(o.rect, true, c.caps);
            c.tick(Instant::now(), plan, false, true);
            assert!(!c.native_corners);
            assert_eq!(c.layers.radius, 24);
            if o.corner.is_some() {
                assert_eq!(
                    attr(h, DWMWA_WINDOW_CORNER_PREFERENCE),
                    Some(DWMWCP_DONOTROUND as u32)
                );
                assert_eq!(c.border, Some(DWMWA_COLOR_NONE));
            }
            // Simulate an application clearing our region.
            assert_ne!(SetWindowRgn(h, null_mut(), 0), 0);
            c.tick(Instant::now(), plan, false, true);
            assert!(c.native_corners);
            let dpi = GetDpiForWindow(h).max(96);
            let expected_radius = ((8 * dpi + 48) / 96) as i32;
            assert_eq!(c.layers.radius, expected_radius);
            if o.corner.is_some() {
                assert_eq!(
                    attr(h, DWMWA_WINDOW_CORNER_PREFERENCE),
                    Some(DWMWCP_ROUND as u32)
                );
            }
            c.suspend();
            RemovePropW(h, tag);
            DestroyWindow(h);
        }
    }

    #[test]
    fn auto_caption_compat_targets_extended_caption_hosts_only() {
        unsafe {
            let instance = GetModuleHandleW(null());
            let host_class = w!("InputNonClientPointerSource");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: host_class,
                ..Default::default()
            };
            let registered = RegisterClassW(&wc) != 0;
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_OVERLAPPEDWINDOW,
                -2000,
                -2000,
                400,
                300,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!h.is_null());
            let tag = w!("Lattide.Restore.1");
            assert_ne!(SetPropW(h, tag, 1usize as HANDLE), 0);
            let corner = attr(h, DWMWA_WINDOW_CORNER_PREFERENCE);
            let o = Original {
                id: h as usize,
                pid: pid(h),
                rect: rect(h).unwrap(),
                border: original_border(h, corner),
                corner,
                backdrop: attr(h, DWMWA_SYSTEMBACKDROP_TYPE),
                cookie: 1,
                layered: false,
            };
            let mut c = Client::new(o, "auto-compat-test".into());
            let mut effects = lattide_visual_effects::Effects {
                corner_radius: 24,
                caption_compat: CaptionCompat::Auto,
                animation_ms: 0,
                ..Default::default()
            };
            c.tick(
                Instant::now(),
                effects.plan(o.rect, true, c.caps),
                false,
                true,
            );
            assert!(!c.preserve_caption);
            assert!(!c.native_corners);
            assert_eq!(c.layers.radius, 24);

            // Attach a WinUI-style caption host child window; Auto should switch to system corners.
            let child = CreateWindowExW(
                0,
                host_class,
                null(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                100,
                32,
                h,
                null_mut(),
                instance,
                null(),
            );
            assert!(!child.is_null());
            c.tick(
                Instant::now(),
                effects.plan(o.rect, true, c.caps),
                false,
                true,
            );
            assert!(c.preserve_caption);
            assert!(c.native_corners);
            assert!(GetPropW(h, w!("Lattide.CornerMask.1")).is_null());

            // Explicit Off must still override runtime caption-host detection.
            effects.caption_compat = CaptionCompat::Off;
            c.tick(
                Instant::now(),
                effects.plan(o.rect, true, c.caps),
                false,
                true,
            );
            assert!(!c.preserve_caption);
            assert!(!c.native_corners);
            assert_eq!(c.layers.radius, 24);

            c.suspend();
            RemovePropW(h, tag);
            DestroyWindow(h);
            if registered {
                UnregisterClassW(host_class, instance);
            }
        }
    }
}
