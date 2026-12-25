//! Title and utility panels have independent lifetimes so a pinned list
//! can stay open while browsing the calendar or adjusting volume.
use super::*;
use crate::switcher::{Anchor, Panel};
use std::process::{Child, Command as Process};
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(1);

pub(super) struct Attached {
    kind: Panel,
    child: Child,
}

fn properties(panel: Panel) -> (*const u16, *const u16) {
    match panel {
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
    pub fn toggle_panel(&mut self, kind: Panel, cmd: &mut Process) -> std::io::Result<()> {
        let index = usize::from(kind != Panel::Switcher);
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
            Ok(child) => self.panels[index] = Some(Attached { kind, child }),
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
    let (center, token) = properties(kind);
    let hwnd = owner as HWND;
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
