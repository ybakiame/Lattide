//! Title and utility panels have independent lifetimes so a pinned list
//! can stay open while browsing the calendar or adjusting volume.
use super::*;
use crate::widget::PanelData as Data;
use lattide_config::{CustomWidget, WidgetId};
use std::{
    io::Write,
    process::Stdio,
    sync::{
        Arc, Mutex,
        mpsc::{SyncSender, sync_channel},
    },
};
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
    sender: SyncSender<()>,
    pending: Arc<Mutex<Option<Data>>>,
    last: Option<Data>,
}
impl Stream {
    fn new(definition: CustomWidget, child: &mut Child) -> std::io::Result<Self> {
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
                    // Compare only frames actually written. Coalesced updates may have skipped a change.
                    if data.cover.is_some() && data.cover == last_cover {
                        data.reuse_cover = true;
                        data.cover = None;
                    } else {
                        last_cover.clone_from(&data.cover);
                    }
                    if serde_json::to_writer(&mut pipe, &data).is_err()
                        || pipe.write_all(b"\n").is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            definition,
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
        Panel::Custom(_, true) => (w!("Lattide.SideCenter"), w!("Lattide.SidePanel")),
        Panel::Custom(_, false) => (w!("Lattide.WidgetCenter"), w!("Lattide.WidgetPanel")),
        Panel::Switcher => (w!("Lattide.TitleCenter"), w!("Lattide.TitlePanel")),
        Panel::Calendar | Panel::Volume => {
            (w!("Lattide.UtilityCenter"), w!("Lattide.UtilityPanel"))
        }
    }
}

impl Bar {
    pub fn owns_panel(&self, pid: u32) -> bool {
        self.panels.iter().flatten().any(|p| p.child.id() == pid)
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
        let x = 1 + (slot.left + slot.right) / 2;
        unsafe { SetPropW(self.hwnd, properties(kind).0, x as usize as HANDLE) != 0 }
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
        if !MODEL.with_borrow(|m| self.position(kind, &m.slots)) {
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
                    w.panel == stream.definition.panel && w.name == stream.definition.name
                })
            {
                if let Some(data) = instance.panel_data(index == 3) {
                    artwork |= data.nodes.as_ref().is_some_and(|nodes| {
                        !lattide_config::WidgetNode::of_kind(nodes, lattide_config::NodeKind::Cover)
                            .is_empty()
                    });
                    stream.publish(&data);
                } else {
                    self.detach(index);
                }
            } else {
                self.detach(index);
            }
        }
        if !artwork {
            media_widget::release_cover();
        }
    }
    pub fn toggle_panel(
        &mut self,
        kind: Panel,
        cmd: &mut Process,
        config: &Config,
    ) -> std::io::Result<()> {
        let index = match kind {
            Panel::Switcher => 0,
            Panel::Custom(_, false) => 2,
            Panel::Custom(_, true) => 3,
            _ => 1,
        };
        if let Panel::Custom(id, pinned) = kind {
            let other = if pinned { 2 } else { 3 };
            if self.panels[other]
                .as_ref()
                .is_some_and(|p| p.kind.widget() == Widget::Custom(id))
            {
                self.detach(other);
            }
            cmd.stdin(Stdio::piped());
        }
        if let Some(mut old) = self.detach(index)
            && old.kind == kind
            && old.child.try_wait()?.is_none()
        {
            return Ok(());
        }
        if !MODEL.with_borrow(|m| self.position(kind, &m.slots)) {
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
                    match Stream::new(definition.clone(), &mut child) {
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
pub fn panel_anchor(kind: Panel, owner: usize, generation: usize) -> Option<Anchor> {
    let hwnd = owner as HWND;
    let (mut center, mut token) = properties(kind);
    if let Panel::Custom(id, pinned) = kind
        && unsafe { GetPropW(hwnd, token) } as usize != generation
    {
        (center, token) = properties(Panel::Custom(id, !pinned));
    }
    let mut bar = RECT::default();
    let mut area = RECT::default();
    unsafe {
        let x = GetPropW(hwnd, center) as usize;
        if x == 0
            || generation == 0
            || GetPropW(hwnd, token) as usize != generation
            || GetWindowRect(hwnd, &mut bar) == 0
            || SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) == 0
        {
            return None;
        }
        let scale = 96. / GetDpiForWindow(hwnd).max(1) as f32;
        Some(Anchor {
            center: (bar.left + x as i32 - 1) as f32 * scale,
            top: bar.bottom as f32 * scale,
            bottom: area.bottom as f32 * scale,
            left: area.left as f32 * scale,
            right: area.right as f32 * scale,
        })
    }
}
