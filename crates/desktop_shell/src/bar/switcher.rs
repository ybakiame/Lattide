//! Title and utility panels have independent lifetimes so a pinned list
//! can stay open while browsing the calendar or adjusting volume.
use super::*;
use crate::widget::{PanelData as Data, PanelMode};
use lattide_config::widget_data::PanelAnchor;
use lattide_config::{CustomWidget, WidgetId};
use std::{
    io::Write,
    process::Stdio,
    sync::{
        Arc, Mutex,
        mpsc::{SyncSender, sync_channel},
    },
};
pub(super) const CLOSE_PANEL: u32 = WM_APP + 0x345;
pub fn close_panel(owner: usize, generation: usize) -> bool {
    unsafe { PostMessageW(owner as HWND, CLOSE_PANEL, generation, 0) != 0 }
}

pub(super) const BUTTON: u32 = WM_APP + 0x344;

pub fn panel_button(owner: usize, generation: usize, index: u16, button_token: usize) {
    // Keep the displayed button layout and player generation with this click across the panel pipe.
    let payload = (button_token << 16) | usize::from(index);
    unsafe {
        PostMessageW(owner as HWND, BUTTON, generation, payload as isize);
    }
}
struct Stream {
    definition: CustomWidget,
    mode: PanelMode,
    sender: SyncSender<()>,
    pending: Arc<Mutex<Option<Data>>>,
    last: Option<Data>,
}
impl Stream {
    fn new(definition: CustomWidget, mode: PanelMode, child: &mut Child) -> std::io::Result<Self> {
        let (sender, rx) = sync_channel(1);
        let pending = Arc::new(Mutex::new(None::<Data>));
        let reader = pending.clone();
        let mut pipe = child.stdin.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
        std::thread::Builder::new()
            .name("widget-view".into())
            .spawn(move || {
                let mut last_cover = None;
                for () in rx {
                    let Some(mut data) = reader.lock().unwrap().take() else {
                        continue;
                    };
                    data.compact_cover(&mut last_cover);
                    if serde_json::to_writer(&mut pipe, &data).is_err()
                        || pipe.write_all(b"\n").is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            definition,
            mode,
            sender,
            pending,
            last: None,
        })
    }
    fn publish(&mut self, data: &Data) {
        if self.last.as_ref() != Some(data) {
            // A blocked pipe must never hold up the manager or queue stale frames.
            if self.pending.lock().unwrap().replace(data.clone()).is_none() {
                let _ = self.sender.try_send(());
            }
            self.last = Some(data.clone());
        }
    }
}

use crate::switcher::{Anchor, Panel};
use std::process::{Child, Command as Process};
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(1);

pub(super) struct Attached {
    kind: Panel,
    child: Child,
    generation: usize,
    stream: Option<Stream>,
}

fn properties(panel: Panel) -> (*const u16, *const u16) {
    match panel {
        Panel::Custom(_, true) => (w!("Lattide.SideAnchor"), w!("Lattide.SidePanel")),
        Panel::Custom(_, false) => (w!("Lattide.WidgetAnchor"), w!("Lattide.WidgetPanel")),
        Panel::Switcher => (w!("Lattide.TitleCenter"), w!("Lattide.TitlePanel")),
        Panel::Calendar | Panel::Volume => {
            (w!("Lattide.UtilityCenter"), w!("Lattide.UtilityPanel"))
        }
    }
}

impl Bar {
    /// Exercise the native custom panel properties on a verification bar
    /// without starting a renderer. Return points relative to its display.
    pub fn probe_custom_anchor(&self, offset: i32) -> Option<Anchor> {
        if self.panels.iter().any(Option::is_some) {
            return None;
        }
        let kind = Panel::Custom(WidgetId::parse("probe").ok()?, false);
        let slot = Slot {
            widget: kind.widget(),
            workspace: None,
            skin: Default::default(),
            left: offset - 1,
            right: offset + 1,
        };
        let (center, token) = properties(kind);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        if !self.position(kind, &[slot]) {
            return None;
        }
        let anchor = unsafe {
            SetPropW(self.hwnd, token, generation as HANDLE);
            let result = panel_anchor(kind, self.hwnd as usize, generation, |_| Some([0., 0.]));
            RemovePropW(self.hwnd, token);
            RemovePropW(self.hwnd, center);
            result
        };
        anchor.filter(|_| panel_anchor(kind, self.hwnd as usize, generation, |_| None).is_none())
    }

    pub fn owns_panel(&self, pid: u32) -> bool {
        self.panels.iter().flatten().any(|p| p.child.id() == pid)
    }
    /// A delayed close must not dismiss a newer panel in the same slot.
    pub fn close_custom(&mut self, generation: usize) -> Option<u32> {
        let index = (2..4).find(|&i| {
            self.panels[i]
                .as_ref()
                .is_some_and(|p| p.generation == generation)
        })?;
        self.detach(index).map(|panel| panel.child.id())
    }
    pub fn dismiss_panel(&mut self) {
        self.detach(0);
    }
    fn detach(&mut self, index: usize) -> Option<Attached> {
        let panel = self.panels[index].take()?;
        let (center, token) = properties(panel.kind);
        unsafe {
            RemovePropW(self.hwnd, token);
            RemovePropW(self.hwnd, center);
        }
        Some(panel)
    }
    fn position(&self, kind: Panel, slots: &[Slot]) -> bool {
        let Some(slot) = slots.iter().find(|s| s.widget == kind.widget()) else {
            return false;
        };
        let middle = slot.left + (slot.right - slot.left) / 2;
        let value = if let Panel::Custom(id, sidebar) = kind {
            let align = self
                .instances
                .0
                .get(&id)
                .and_then(|i| i.panel_anchor(sidebar))
                .unwrap_or(PanelAnchor::Center);
            // One property keeps the edge and its physical offset atomic.
            // Zero is reserved for a detached window.
            let (x, tag) = match align {
                PanelAnchor::Start => (slot.left, 1),
                PanelAnchor::Center => (middle, 2),
                PanelAnchor::End => (slot.right, 3),
            };
            (x as usize) << 2 | tag
        } else {
            middle as usize + 1
        };
        unsafe { SetPropW(self.hwnd, properties(kind).0, value as HANDLE) != 0 }
    }
    pub(super) fn update_anchor(&mut self, slots: &[Slot]) {
        for i in 0..self.panels.len() {
            if let Some(p) = &mut self.panels[i] {
                let kind = p.kind;
                if !matches!(p.child.try_wait(), Ok(None)) || !self.position(kind, slots) {
                    self.detach(i);
                }
            }
        }
    }
    // Transfer a running view to the other anchor without restarting the
    // renderer, losing its scroll position, or replacing the script instance.
    pub(super) fn repin(&mut self, generation: usize) {
        let Some(from) = (2..4).find(|&i| {
            self.panels[i]
                .as_ref()
                .is_some_and(|p| p.generation == generation)
        }) else {
            return;
        };
        let to = 5 - from;
        let Panel::Custom(id, _) = self.panels[from].as_ref().unwrap().kind else {
            return;
        };
        let kind = Panel::Custom(id, to == 3);
        self.detach(to);
        if !self.state.read(|m| self.position(kind, &m.slots)) {
            return;
        }
        let (center, token) = properties(kind);
        if unsafe { SetPropW(self.hwnd, token, generation as HANDLE) } == 0 {
            unsafe {
                RemovePropW(self.hwnd, center);
            }
            return;
        }
        if let Some(mut p) = self.detach(from) {
            p.kind = kind;
            if let Some(stream) = &mut p.stream {
                stream.mode = if to == 3 {
                    PanelMode::Sidebar
                } else {
                    PanelMode::Popup
                };
            }
            self.panels[to] = Some(p);
        }
    }

    pub(super) fn visible_panel(&self, id: WidgetId) -> Option<String> {
        self.panels.iter().flatten().find_map(|p| match p.kind {
            Panel::Custom(owner, pinned) if owner == id => {
                Some(if pinned { "sidebar" } else { "popup" }.to_owned())
            }
            _ => None,
        })
    }

    pub(super) fn button_surface(&self, generation: usize) -> Option<bool> {
        let panel = self
            .panels
            .iter()
            .flatten()
            .find(|p| p.generation == generation)?;
        match panel.kind {
            Panel::Custom(_, pinned) => Some(pinned),
            _ => None,
        }
    }
    pub(super) fn custom_owner(&self, generation: usize) -> Option<WidgetId> {
        let panel = self
            .panels
            .iter()
            .flatten()
            .find(|p| p.generation == generation)?;
        Some(panel.stream.as_ref()?.definition.id)
    }
    pub(super) fn refresh_custom_panels(&mut self, config: &Config) {
        let mut artwork = false;
        for index in 2..self.panels.len() {
            let Some(stream) = self.panels[index].as_mut().and_then(|a| a.stream.as_mut()) else {
                continue;
            };
            let id = stream.definition.id;
            if let Some(instance) = self.instances.0.get(&id)
                && config.custom(id).is_some_and(|w| {
                    w.panel == stream.definition.panel
                        && w.name == stream.definition.name
                        && w.extension == stream.definition.extension
                        && (w.extension.is_none() || (config.external_enabled && w.script_enabled))
                        && (!matches!(stream.mode, PanelMode::Preview | PanelMode::Fixed)
                            || instance.hover_enabled(w))
                })
            {
                if let Some(data) = instance.panel_data(stream.mode, |generation| {
                    artwork = true;
                    self.state.cover(generation)
                }) {
                    stream.publish(&data);
                } else {
                    self.detach(index);
                }
            } else {
                self.detach(index);
            }
        }
        if !artwork {
            self.state.release_cover();
        }
    }
    fn popup(&self) -> Option<(WidgetId, PanelMode)> {
        let stream = self.panels[2].as_ref()?.stream.as_ref()?;
        Some((stream.definition.id, stream.mode))
    }
    pub(super) fn fixed_popup(&self) -> Option<WidgetId> {
        self.popup()
            .filter(|(_, mode)| *mode == PanelMode::Fixed)
            .map(|(id, _)| id)
    }
    fn hover_enabled(&self, config: &Config, id: WidgetId) -> bool {
        config.external_enabled
            && config.custom(id).is_some_and(|w| {
                self.instances
                    .0
                    .get(&id)
                    .is_some_and(|i| i.hover_enabled(w))
            })
    }
    // Sample only while the pointer is on a trigger or a preview is alive.
    // WindowFromPoint excludes occluded slots and also works across processes.
    pub fn poll_hover(&mut self, config: &Config) -> Option<Panel> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON,
        };
        let preview = matches!(self.popup(), Some((_, PanelMode::Preview)));
        if !preview && !self.state.tracking.get() {
            return None;
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return None;
        }
        let down = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) < 0 };
        self.hover_at(
            config,
            Instant::now(),
            point,
            down(VK_LBUTTON) || down(VK_RBUTTON),
            preview && down(VK_ESCAPE),
        )
    }

    fn hover_at(
        &mut self,
        config: &Config,
        now: Instant,
        mut point: POINT,
        dragging: bool,
        escape: bool,
    ) -> Option<Panel> {
        let mut owner = 0;
        let hit = unsafe {
            let hit = WindowFromPoint(point);
            GetWindowThreadProcessId(hit, &mut owner);
            hit
        };
        let over_panel = self.panels[2]
            .as_ref()
            .is_some_and(|p| owner == p.child.id());
        let trigger = if hit == self.hwnd && unsafe { ScreenToClient(self.hwnd, &mut point) } != 0 {
            self.state.read(|m| {
                let slot = m.slots.iter().find(|s| s.contains(point.x))?;
                let Widget::Custom(id) = slot.widget else {
                    return None;
                };
                if self.panels[3]
                    .as_ref()
                    .is_some_and(|p| p.kind == Panel::Custom(id, true))
                {
                    return None;
                }
                self.hover_enabled(config, id).then_some(id)
            })
        } else {
            None
        };
        self.state.tracking.set(trigger.is_some());
        match self
            .hover
            .sample(now, trigger, self.popup(), over_panel, dragging, escape)
        {
            hover::Change::Open(id) => Some(Panel::Custom(id, false)),
            hover::Change::Close => {
                self.detach(2);
                self.dirty.store(true, Ordering::Release);
                None
            }
            hover::Change::None => None,
        }
    }

    pub fn toggle_panel(
        &mut self,
        kind: Panel,
        preview: bool,
        cmd: &mut Process,
        config: &Config,
    ) -> std::io::Result<()> {
        let index = match kind {
            Panel::Switcher => 0,
            Panel::Custom(_, false) => 2,
            Panel::Custom(_, true) => 3,
            _ => 1,
        };
        let mut mode = PanelMode::Popup;
        if let Panel::Custom(id, pinned) = kind {
            let hover = self.hover_enabled(config, id);
            if preview {
                if !hover || pinned || self.panels[2].is_some() || self.visible_panel(id).is_some()
                {
                    return Ok(());
                }
                mode = PanelMode::Preview;
            } else if pinned {
                mode = PanelMode::Sidebar;
            } else if hover {
                mode = PanelMode::Fixed;
            }
            // Promote in place even if the renderer is still starting up.
            if !preview
                && let Some(p) = &mut self.panels[2]
                && p.kind == Panel::Custom(id, false)
                && p.child.try_wait()?.is_none()
                && let Some(stream) = &mut p.stream
                && (pinned || stream.mode == PanelMode::Preview)
            {
                if pinned {
                    let generation = p.generation;
                    self.repin(generation);
                } else {
                    stream.mode = mode;
                }
                self.refresh_custom_panels(config);
                return Ok(());
            }
            let other = if pinned { 2 } else { 3 };
            if self.panels[other]
                .as_ref()
                .is_some_and(|p| p.kind.widget() == Widget::Custom(id))
            {
                self.detach(other);
            }
            cmd.arg(id.as_str())
                .arg(match mode {
                    PanelMode::Sidebar => "sidebar",
                    PanelMode::Preview => "hover",
                    _ => "popup",
                })
                .stdin(Stdio::piped());
        } else if kind == Panel::Switcher {
            cmd.arg(config.title_action.key());
        }
        if let Some(mut old) = self.detach(index)
            && old.kind == kind
            && old.child.try_wait()?.is_none()
        {
            return Ok(());
        }
        if !self.state.read(|m| self.position(kind, &m.slots)) {
            return Ok(());
        }
        let (center, token) = properties(kind);
        // Publish the anchor before the child can read it.
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        if unsafe { SetPropW(self.hwnd, token, generation as HANDLE) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        match cmd
            .arg((self.hwnd as usize).to_string())
            .arg(generation.to_string())
            .spawn()
        {
            Ok(mut child) => {
                let stream = if let Panel::Custom(id, _) = kind {
                    let definition = config.custom(id).ok_or(std::io::ErrorKind::InvalidInput)?;
                    match Stream::new(definition.clone(), mode, &mut child) {
                        Ok(stream) => Some(stream),
                        Err(error) => {
                            unsafe {
                                RemovePropW(self.hwnd, token);
                                RemovePropW(self.hwnd, center);
                            }
                            let _ = child.kill();
                            return Err(error);
                        }
                    }
                } else {
                    None
                };
                self.panels[index] = Some(Attached {
                    kind,
                    child,
                    generation,
                    stream,
                });
                self.refresh_custom_panels(config);
            }
            Err(e) => {
                unsafe {
                    RemovePropW(self.hwnd, token);
                    RemovePropW(self.hwnd, center);
                }
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Read geometry only while the same panel is attached.
pub fn panel_anchor(
    kind: Panel,
    owner: usize,
    generation: usize,
    origin: impl FnOnce(&str) -> Option<[f32; 2]>,
) -> Option<Anchor> {
    let hwnd = owner as HWND;
    let (mut center, mut token) = properties(kind);
    if let Panel::Custom(id, pinned) = kind
        && unsafe { GetPropW(hwnd, token) } as usize != generation
    {
        (center, token) = properties(Panel::Custom(id, !pinned));
    }
    let mut bar = RECT::default();
    let mut monitor = MONITORINFOEXW::default();
    monitor.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        let x = GetPropW(hwnd, center) as usize;
        if x == 0
            || generation == 0
            || GetPropW(hwnd, token) as usize != generation
            || GetWindowRect(hwnd, &mut bar) == 0
            || GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL),
                &mut monitor.monitorInfo,
            ) == 0
        {
            return None;
        }
        let (offset, align) = if matches!(kind, Panel::Custom(..)) {
            let align = match x & 3 {
                1 => PanelAnchor::Start,
                2 => PanelAnchor::Center,
                3 => PanelAnchor::End,
                _ => return None,
            };
            (x >> 2, align)
        } else {
            (x - 1, PanelAnchor::Center)
        };
        let area = monitor.monitorInfo.rcWork;
        let rect = monitor.monitorInfo.rcMonitor;
        let dpi = GetDpiForWindow(hwnd);
        let logical = if monitor.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0 {
            [0., 0.]
        } else {
            // Match NSH's DisplayId by device interface, including its fallback.
            origin(&display_id(&monitor)).unwrap_or_else(|| {
                // Before NSH has published displays, seed initial placement
                // with the primary scale. Dock::follow refines it at mount.
                let scale = GetDpiForSystem().max(1) as f32 / 96.;
                [rect.left as f32 / scale, rect.top as f32 / scale]
            })
        };
        Anchor::from_pixels(
            bar.left.checked_add(i32::try_from(offset).ok()?)?,
            align,
            bar.bottom,
            [area.left, area.top, area.right, area.bottom],
            dpi,
        )
        .map(|a| a.on_display([rect.left, rect.top], logical, dpi))
    }
}

pub fn display_id(monitor: &MONITORINFOEXW) -> String {
    unsafe {
        let mut device = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let key: &[u16] = if EnumDisplayDevicesW(
            monitor.szDevice.as_ptr(),
            0,
            &mut device,
            EDD_GET_DEVICE_INTERFACE_NAME,
        ) != 0
            && device.DeviceID[0] != 0
        {
            &device.DeviceID
        } else {
            &monitor.szDevice
        };
        let end = key.iter().position(|&c| c == 0).unwrap_or(key.len());
        String::from_utf16_lossy(&key[..end])
    }
}
