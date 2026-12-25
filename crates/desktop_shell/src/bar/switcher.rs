//! A child follows a single title. Removing the widget or replacing the bar
//! invalidates its anchor without relying on window titles or process names.
use super::*;
use crate::switcher::Anchor;
use std::process::Command as Process;
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(1);

const CENTER: *const u16 = w!("Lattide.TitleCenter");
const PANEL: *const u16 = w!("Lattide.TitlePanel");

impl Bar {
    pub fn panel_pid(&self) -> Option<u32> {
        self.panel.as_ref().map(|c| c.id())
    }
    pub fn dismiss_panel(&mut self) {
        unsafe {
            RemovePropW(self.hwnd, PANEL);
        }
        self.panel = None;
    }
    pub(super) fn update_anchor(&mut self, slots: &[Slot]) {
        unsafe {
            if let Some(slot) = slots.iter().find(|s| s.widget == Widget::Title) {
                let center = 1 + (slot.left + slot.right) / 2;
                SetPropW(self.hwnd, CENTER, center as usize as HANDLE);
            } else {
                RemovePropW(self.hwnd, CENTER);
                self.dismiss_panel();
            }
        }
    }
    pub fn toggle_panel(&mut self, cmd: &mut Process) -> std::io::Result<()> {
        if let Some(mut child) = self.panel.take()
            && child.try_wait()?.is_none()
        {
            unsafe {
                RemovePropW(self.hwnd, PANEL);
            }
            return Ok(());
        }
        // Publish before spawning. The child may read its initial position
        // before CreateProcess returns on the manager thread.
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        if unsafe { SetPropW(self.hwnd, PANEL, generation as HANDLE) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        match cmd
            .arg((self.hwnd as usize).to_string())
            .arg(generation.to_string())
            .spawn()
        {
            Ok(child) => self.panel = Some(child),
            Err(e) => {
                self.dismiss_panel();
                return Err(e);
            }
        }
        Ok(())
    }
}

/// Read geometry only while the same panel is attached.
pub fn panel_anchor(owner: usize, generation: usize) -> Option<Anchor> {
    let hwnd = owner as HWND;
    let mut bar = RECT::default();
    let mut area = RECT::default();
    unsafe {
        let x = GetPropW(hwnd, CENTER) as usize;
        if x == 0
            || generation == 0
            || GetPropW(hwnd, PANEL) as usize != generation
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
