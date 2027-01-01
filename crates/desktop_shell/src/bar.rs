mod custom;
mod hover;
mod mark;
pub use crate::widget::state::{Store, Suspended};
mod feeds;
mod spans;
use crate::widget::{Gesture, builtin};
use feeds::reader as build;
pub use feeds::{run_build_host, run_feed_host};
use lattide_config::BuildSource;
use lattide_control::build::{Diagnostics, Status as BuildStatus};
use std::collections::{BTreeMap, VecDeque};
pub use switcher::{close_panel, panel_button};
mod media_widget;
mod slots;
mod switcher;
pub use switcher::{display_id, panel_anchor};
mod usage;
mod volume;
use crate::media::Track;
use lattide_config::Config;
use lattide_config::Widget;
use lattide_control::Command;
use media_widget::MediaSlot;
pub use slots::Action;
use slots::{Layout, Slot};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{
            LibraryLoader::GetModuleHandleW,
            SystemServices::{MK_CONTROL, MK_SHIFT},
        },
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
const CLASS: *const u16 = w!("Lattide.Bar");
#[derive(Default, PartialEq)]
struct Model {
    theme: lattide_config::Appearance,
    title: String,
    launcher: String,
    center: String,
    underline: bool,
    hide_controls: bool,
    volume_step: i16,
    fixed: Option<lattide_config::WidgetId>,
    compiled: BTreeMap<lattide_config::WidgetId, spans::BarView>,
    custom: BTreeMap<lattide_config::WidgetId, String>,
    echo: Option<String>,
    track: Option<Track>,
    slots: Vec<Slot>,
    workspace_names: [String; 9],
    build: Diagnostics,
    cpu: String,
    memory: String,
    clock: String,
    volume: String,
    counts: [usize; 9],
    current: usize,
    height: i32,
    width: i32,
    warning: bool,
    radius: i32,
}
impl Model {
    fn click(&self, input: &BarState, x: i32) {
        let Some(&slot) = self.slots.iter().find(|slot| slot.contains(x)) else {
            return;
        };
        if let Widget::Custom(id) = slot.widget
            && let Some(v) = self.compiled.get(&id)
            && let Some(n) = v.hit(slot.left, slot.right, x)
        {
            input.enqueue(Action::Custom(id, Gesture::Button(n)));
        } else if let Some(cmd) = slot.command() {
            input.enqueue(cmd);
        } else if slot.widget == Widget::Media
            && let Some(track) = &self.track
        {
            MediaSlot::new(slot, self.height, self.hide_controls).click(
                input,
                track,
                x,
                self.height,
            );
        }
    }
}
// The window procedure may re-enter while a panel is being positioned.
// Resolve a handle first and release the registry borrow before dispatch.
thread_local! {
    static BARS: RefCell<BTreeMap<usize, Rc<BarState>>> = const { RefCell::new(BTreeMap::new()) };
}
#[derive(Default)]
struct BarState {
    model: RefCell<Model>,
    mark: RefCell<mark::Mark>,
    tracking: Cell<bool>,
    wheel: Cell<Option<(lattide_config::WidgetId, i32)>>,
    actions: RefCell<VecDeque<Action>>,
    player: RefCell<Option<crate::media::Subscription>>,
    volume: RefCell<Option<(crate::audio::Audio, crate::audio::VolumeWheel)>>,
}
impl BarState {
    fn read<T>(&self, f: impl FnOnce(&Model) -> T) -> T {
        f(&self.model.borrow())
    }
    fn enqueue(&self, action: Action) {
        let mut q = self.actions.borrow_mut();
        if q.len() < 32 {
            q.push_back(action);
        }
    }
}

pub fn height(dpi: i32) -> i32 {
    (dpi * 36 + 48) / 96
}
fn margin(c: &Config) -> i32 {
    if c.bar_floating {
        i32::from(c.bar_margin)
    } else {
        0
    }
}
pub fn reserved(c: &Config, dpi: i32) -> i32 {
    height(dpi) + margin(c)
}
pub struct Bar {
    state: Rc<BarState>,
    dirty: Arc<AtomicBool>,
    wake: crate::widget::tsx::Wake,
    hwnd: HWND,
    floating: bool,
    echo: Option<(Instant, String)>,
    meter: usage::Meter,
    build: Option<build::Subscription>,
    hover: hover::Hover,
    panels: [Option<switcher::Attached>; 4],
    instances: custom::Instances,
    suspended: Suspended,
    feeds: feeds::Feeds,
}
impl Drop for Bar {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            BARS.with_borrow_mut(|bars| bars.remove(&(self.hwnd as usize)));
        }
    }
}
impl Bar {
    pub fn click(&self) -> Option<Action> {
        self.state.actions.borrow_mut().pop_front()
    }
    pub fn take_update(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }
    pub fn owner_id(&self) -> usize {
        self.hwnd as usize
    }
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
            let dirty = Arc::new(AtomicBool::new(false));
            let weak = Arc::downgrade(&dirty);
            let target = h as usize;
            let wake = Arc::new(move || {
                if let Some(flag) = weak.upgrade()
                    && !flag.swap(true, Ordering::AcqRel)
                {
                    PostMessageW(target as HWND, WM_NULL, 0, 0);
                }
            });
            let state = Rc::new(BarState::default());
            BARS.with_borrow_mut(|bars| bars.insert(target, state.clone()));
            Ok(Self {
                state,
                dirty,
                wake,
                hwnd: h,
                floating,
                echo: None,
                meter: Default::default(),
                build: None,
                hover: Default::default(),
                panels: [None, None, None, None],
                instances: Default::default(),
                suspended: Default::default(),
                feeds: Default::default(),
            })
        }
    }
    pub fn notify(&mut self, message: String) {
        self.echo = Some((Instant::now() + Duration::from_millis(1450), message));
    }
    pub fn build_status(&self) -> (Option<BuildSource>, Diagnostics) {
        (
            self.build.as_ref().map(|b| b.source),
            self.state.read(|m| m.build),
        )
    }
    pub fn update(
        &mut self,
        area: [i32; 4],
        dpi: i32,
        config: &Config,
        layout: &lattide_control::Layout,
    ) {
        let current = layout.current;
        let warning = layout.warning;
        let counts = layout.counts();
        let title = layout
            .windows
            .iter()
            .find(|w| w.active)
            .map(|w| lattide_control::window_label(w.id))
            .unwrap_or_default();
        let [x, y, width, ..] = area;
        let inset = margin(config);
        let (x, y, width) = (x + inset, y + inset, (width - 2 * inset).max(1));
        let height = height(dpi);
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
        let mut zones = config.bar_zones();
        let mut requested = zones.concat();
        let mut custom_build = false;
        for &widget in zones.iter().flatten() {
            if let Widget::Custom(id) = widget
                && let Some(item) = config.custom(id)
                && item.extension.is_none()
            {
                for (token, kind) in [
                    ("{cpu}", Widget::Cpu),
                    ("{memory}", Widget::Memory),
                    ("{media}", Widget::Media),
                    ("{volume}", Widget::Volume),
                    ("{build}", Widget::Build),
                ] {
                    if item.label.contains(token)
                        || crate::widget::uses(&item.panel, token)
                        || (config.external_enabled
                            && item.script_enabled
                            && item.script.contains(&format!(".{}", kind.key())))
                    {
                        custom_build |= kind == Widget::Build;
                        requested.push(kind);
                    }
                }
            }
        }
        let native_media = requested.contains(&Widget::Media);
        let track = if native_media {
            self.state.snapshot(true, &self.wake)
        } else {
            None
        };
        if track.is_none() {
            for zone in &mut zones {
                zone.retain(|w| *w != Widget::Media);
            }
        }
        if warning && !zones.iter().any(|z| z.contains(&Widget::Center)) {
            zones[2].push(Widget::Center);
        }
        let arrange = |zones: &[Vec<Widget>; 3]| {
            Layout {
                width,
                height,
                current,
                counts: &counts,
                names: &config.workspace_names[..config.workspace_count(current, &counts)],
                zones,
                config,
            }
            .slots()
        };
        // A script which has hidden its slot must keep receiving ticks.
        // Reclaim its space before selecting the other active instances.
        let mut hidden = Vec::new();
        for zone in &mut zones {
            zone.retain(|w| {
                if self.shown(w) {
                    true
                } else {
                    hidden.push(*w);
                    false
                }
            });
        }
        use lattide_config::WidgetPermission;
        let needs = |slots: &[Slot], permission| {
            config.external_enabled
                && slots.iter().any(|slot| {
                    let Widget::Custom(id) = slot.widget else {
                        return false;
                    };
                    config.custom(id).is_some_and(|w| {
                        w.script_enabled
                            && w.extension
                                .as_ref()
                                .is_some_and(|p| p.permissions.contains(&permission))
                    })
                })
        };
        let mut slots = arrange(&zones);
        let visible = slots.iter().any(|s| s.widget == Widget::Build)
            || custom_build
            || needs(&slots, WidgetPermission::Feed);
        let grant = config
            .build_source
            .filter(|_| visible && config.external_enabled);
        if self.build.as_ref().map(|b| b.source) != grant {
            self.build = None;
            self.build = grant.and_then(|source| build::Subscription::start(source).ok());
        }
        let build = self.build.as_ref().map_or_else(
            || Diagnostics {
                status: if !visible {
                    BuildStatus::Off
                } else if grant.is_none() {
                    BuildStatus::Denied
                } else {
                    BuildStatus::Disconnected
                },
                ..Default::default()
            },
            build::Subscription::status,
        );
        if build.status == BuildStatus::Success
            && builtin::flag(config, Widget::Build, "hideSuccess")
        {
            for zone in &mut zones {
                zone.retain(|w| *w != Widget::Build);
            }
            slots = arrange(&zones);
        }
        // Acquire extension services only after overflow slots have been removed.
        let track = if native_media {
            track
        } else {
            self.state
                .snapshot(needs(&slots, WidgetPermission::Media), &self.wake)
        };
        self.state
            .watch_volume(needs(&slots, WidgetPermission::MediaVolume));
        if needs(&slots, WidgetPermission::System) {
            requested.extend([Widget::Cpu, Widget::Memory, Widget::Volume]);
        }
        let (cpu, memory) = self.meter.read(&requested);
        let mut m = Model {
            launcher: builtin::caption(config, Widget::Launcher, ""),
            center: builtin::caption(config, Widget::Center, ""),
            underline: builtin::text(config, Widget::Workspaces, "indicator") == "下划线",
            hide_controls: !builtin::flag(config, Widget::Media, "showControls"),
            volume_step: builtin::volume_step(config),
            fixed: self.fixed_popup(),
            compiled: BTreeMap::new(),
            custom: BTreeMap::new(),
            build,
            theme: config.appearance(),
            volume: self.state.label(requested.contains(&Widget::Volume)),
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
        // Custom widget bindings always receive unformatted source data.
        self.update_custom(config, &mut m, t, &hidden, layout, (area, dpi));
        m.clock = builtin::clock(
            config,
            [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond],
        );
        m.title = builtin::caption(config, Widget::Title, &m.title);
        m.volume = builtin::caption(config, Widget::Volume, &m.volume);
        m.cpu = builtin::caption(config, Widget::Cpu, &m.cpu);
        m.memory = builtin::caption(config, Widget::Memory, &m.memory);
        if !builtin::flag(config, Widget::Media, "showArtist")
            && let Some(track) = &mut m.track
        {
            track.label.clone_from(&track.player.title);
        }
        if m.slots.iter().any(|s| !self.shown(&s.widget)) {
            // A new visibility change will reclaim its space on the next tick.
            m.slots.retain(|s| self.shown(&s.widget));
        }
        self.style_custom(&mut m.slots);
        unsafe {
            let mut r = RECT::default();
            let changed = self.state.read(|old| *old != m);
            let moved = GetWindowRect(self.hwnd, &mut r) == 0
                || [r.left, r.top, r.right - r.left, r.bottom - r.top] != [x, y, width, height];
            if !changed && !moved {
                self.update_anchor(&m.slots);
                return;
            }
            if self.floating
                && !crate::layered::paint(self.hwnd, [x, y, width, height], m.radius, 255, |dc| {
                    paint(dc, &m, &self.state.mark)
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
            self.update_anchor(&m.slots);
            {
                let mut old = self.state.model.borrow_mut();
                if *old != m {
                    *old = m;
                    if !self.floating {
                        InvalidateRect(self.hwnd, null(), 0);
                    }
                }
            }
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(state) = BARS.with_borrow(|bars| bars.get(&(h as usize)).cloned()) else {
        return unsafe { DefWindowProcW(h, msg, wp, lp) };
    };
    match msg {
        switcher::CLOSE_PANEL => {
            state.enqueue(Action::ClosePanel(wp));
            0
        }
        switcher::BUTTON => {
            state.enqueue(Action::PanelButton(wp, lp as u16, (lp as usize) >> 16));
            0
        }
        WM_MOUSEMOVE => {
            state.tracking.set(true);
            0
        }
        WM_PAINT => {
            unsafe {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                state.read(|m| {
                    if m.radius == 0 {
                        paint(dc, m, &state.mark)
                    }
                });
                EndPaint(h, &ps);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let mut point = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            if wp as u32 & (MK_CONTROL | MK_SHIFT) == 0
                && unsafe { ScreenToClient(h, &mut point) } != 0
            {
                let target = state.read(|m| {
                    m.slots
                        .iter()
                        .find(|s| (0..m.height).contains(&point.y) && s.contains(point.x))
                        .map(|s| s.widget)
                });
                let delta = (wp >> 16) as i16;
                match target {
                    Some(Widget::Volume) => {
                        state.wheel(delta, state.read(|m| m.volume_step));
                        return 0;
                    }
                    Some(Widget::Custom(id)) => {
                        let total = state
                            .wheel
                            .get()
                            .filter(|(last, _)| *last == id)
                            .map_or(0, |(_, v)| v)
                            + i32::from(delta);
                        state.wheel.set(Some((id, total % 120)));
                        for _ in 0..(total.abs() / 120).min(8) {
                            state.enqueue(Action::Custom(
                                id,
                                if total > 0 {
                                    Gesture::ScrollUp
                                } else {
                                    Gesture::ScrollDown
                                },
                            ));
                        }
                        return 0;
                    }
                    _ => {}
                }
            }
            unsafe { DefWindowProcW(h, msg, wp, lp) }
        }
        WM_LBUTTONUP => {
            let x = (lp & 65535) as i32;
            state.read(|m| m.click(&state, x));
            0
        }
        WM_RBUTTONUP | WM_MBUTTONUP => {
            let x = lp as i16 as i32;
            let hit = state.read(|m| m.slots.iter().find(|s| s.contains(x)).map(|s| s.widget));
            if let Some(Widget::Custom(id)) = hit {
                state.enqueue(Action::Custom(
                    id,
                    if msg == WM_RBUTTONUP {
                        Gesture::Right
                    } else {
                        Gesture::Middle
                    },
                ));
            } else if msg == WM_RBUTTONUP {
                state.enqueue(Action::Dispatch(Command::Settings));
            }
            0
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}
fn gdi(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn paint(dc: HDC, m: &Model, mark: &RefCell<mark::Mark>) {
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
        let panel = |l: i32, r: i32, inset: i32, c: u32, radius: i32| {
            if r <= l {
                return;
            }
            let diameter = (2 * radius).min(h - 2 * inset).min(r - l);
            if diameter <= 1 {
                fill(
                    RECT {
                        left: l,
                        right: r,
                        top: inset,
                        bottom: h - inset,
                    },
                    gdi(c),
                );
                return;
            }
            let brush = CreateSolidBrush(gdi(c));
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
            RoundRect(dc, l, inset, r, h - inset, diameter, diameter);
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
            DeleteObject(brush);
        };
        for &slot in &m.slots {
            let Slot {
                left: l,
                right: r,
                widget,
                skin,
                ..
            } = slot;
            let mut colors = colors;
            if let Some(fg) = skin.foreground {
                colors.accent = fg;
                colors.text = fg;
                colors.muted = fg;
            }
            if let Some(bg) = skin.background {
                panel(l, r, 2, bg, skin.radius);
            }
            match widget {
                Widget::Custom(id) => {
                    if let Some(v) = m.compiled.get(&id) {
                        v.draw(
                            l,
                            r,
                            colors.text,
                            |s, l, r, fg, points| {
                                // Reserve the reading on narrow slots. Paint compact bars
                                // directly so missing samples never depend on font fallback.
                                let count = points.len() as i32;
                                let width = (r - l - h * 2).min(h * 2);
                                if count == 0 || width < count * 2 {
                                    label(s, l, r, gdi(fg));
                                    return;
                                }
                                let brush = CreateSolidBrush(gdi(fg));
                                let bottom = h * 4 / 5;
                                for (i, point) in points.iter().enumerate() {
                                    let Some(value) = point else { continue };
                                    let i = i as i32;
                                    let rect = RECT {
                                        left: l + width * i / count,
                                        right: l + width * (i + 1) / count - 1,
                                        top: bottom - (i32::from(*value) * h * 3 / 500).max(1),
                                        bottom,
                                    };
                                    FillRect(dc, &rect, brush);
                                }
                                DeleteObject(brush);
                                label(s, l + width, r, gdi(fg));
                            },
                            |l, r, bg, radius| panel(l, r, 3, bg, radius),
                        );
                    } else if let Some(s) = m.custom.get(&id) {
                        label(s, l, r, gdi(colors.text));
                    }
                    if m.fixed == Some(id) {
                        fill(
                            RECT {
                                left: l + 2,
                                top: h - 3,
                                right: r - 2,
                                bottom: h - 1,
                            },
                            gdi(colors.accent),
                        );
                    }
                }
                Widget::Launcher if m.launcher.is_empty() => {
                    mark.borrow_mut().draw(dc, slot, h, colors);
                }
                Widget::Launcher => label(&m.launcher, l, r, gdi(colors.accent)),
                Widget::Workspaces => {
                    let Some((index, named)) = slot.workspace else {
                        continue;
                    };
                    let selected = m.current == index;
                    if selected && m.underline {
                        fill(
                            RECT {
                                left: l + 2,
                                right: r - 2,
                                top: h - 4,
                                bottom: h - 2,
                            },
                            gdi(colors.accent),
                        );
                    } else if selected {
                        panel(
                            l + 2,
                            r - 2,
                            4,
                            crate::bar_palette(m.theme).accent,
                            skin.radius,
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
                        if selected && m.underline {
                            gdi(colors.accent)
                        } else if selected {
                            gdi(colors.base)
                        } else if m.counts[index] > 0 {
                            gdi(colors.text)
                        } else {
                            gdi(colors.muted)
                        },
                    );
                }
                Widget::Title => {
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
                Widget::Center => label(
                    if m.warning { "! TOML" } else { &m.center },
                    l,
                    r,
                    if m.warning {
                        0x799bff
                    } else {
                        gdi(colors.accent)
                    },
                ),
                Widget::Volume => label(&m.volume, l, r, gdi(colors.text)),
                Widget::Clock => label(&m.clock, l, r, gdi(colors.text)),
                Widget::Build => {
                    let (text, color) = match m.build.status {
                        BuildStatus::Denied => ("源未授权", colors.muted),
                        BuildStatus::Incompatible => ("版本不符", colors.muted),
                        BuildStatus::Running => ("构建中", colors.accent),
                        BuildStatus::Success => ("构建通过", colors.accent),
                        BuildStatus::Failed => ("构建失败", colors.text),
                        BuildStatus::Warning => ("构建警告", colors.text),
                        BuildStatus::Starting => ("构建连接中", colors.muted),
                        BuildStatus::Off | BuildStatus::Idle => ("构建待机", colors.muted),
                        BuildStatus::Stale => ("构建已过期", colors.muted),
                        BuildStatus::Timeout => ("构建超时", colors.muted),
                        BuildStatus::Disconnected => ("构建断开", colors.muted),
                        BuildStatus::Invalid | BuildStatus::Oversize | BuildStatus::Unavailable => {
                            ("构建源异常", colors.muted)
                        }
                    };
                    label(text, l, r, gdi(color))
                }
                Widget::Cpu => label(&m.cpu, l, r, gdi(colors.text)),
                Widget::Memory => label(&m.memory, l, r, gdi(colors.text)),
                Widget::Media => {
                    if let Some(track) = &m.track {
                        MediaSlot::new(slot, h, m.hide_controls).draw(track, dc, h, colors, label);
                    }
                }
            }
        }
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
impl Bar {
    pub fn probe_bounds(&self) -> Option<([i32; 4], u32)> {
        let mut r = RECT::default();
        unsafe {
            (GetWindowRect(self.hwnd, &mut r) != 0 && IsWindowVisible(self.hwnd) != 0).then(|| {
                (
                    [r.left, r.top, r.right - r.left, r.bottom - r.top],
                    GetDpiForWindow(self.hwnd),
                )
            })
        }
    }

    pub fn probe_click(&self) {
        let x = self.state.read(|m| {
            m.slots
                .iter()
                .find(|s| matches!(s.workspace, Some((0, _))))
                .map(|s| (s.left + s.right) / 2)
        });
        if let Some(x) = x {
            unsafe {
                SendMessageW(self.hwnd, WM_LBUTTONUP, 0, x as _);
            }
        }
    }
}
