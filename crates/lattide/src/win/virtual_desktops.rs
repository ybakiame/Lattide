//! Keep Lattide strips intact when Explorer switches Windows virtual desktops.
use super::*;
use lifecycle::Lifecycle;
use std::collections::HashMap;
use windows::{
    Win32::{
        Foundation::HWND as Window,
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager},
    },
    core::GUID,
};
use windows_sys::Win32::System::Registry::*;

#[derive(Default)]
pub struct Desktops {
    current: Option<GUID>,
    saved: HashMap<GUID, (Desktop, Lifecycle)>,
    api: Option<IVirtualDesktopManager>,
    initialized: bool,
    enabled: bool,
}

impl Drop for Desktops {
    fn drop(&mut self) {
        drop(self.api.take());
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

impl Desktops {
    pub fn connect() -> Self {
        unsafe {
            let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            Self {
                current: None,
                saved: HashMap::new(),
                initialized,
                enabled: true,
                api: CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok(),
            }
        }
    }

    pub fn current_id(&self) -> u128 {
        self.current.map_or(0, |id| id.to_u128())
    }

    pub fn inactive(&self) -> impl Iterator<Item = (u128, &Desktop, &Lifecycle)> {
        self.saved
            .iter()
            .map(|(id, (desk, life))| (id.to_u128(), desk, life))
    }

    pub fn align(&mut self, other: &Self) {
        self.current = other.current;
    }

    pub fn inactive_mut(&mut self) -> impl Iterator<Item = (u128, &mut Desktop, &mut Lifecycle)> {
        self.saved
            .iter_mut()
            .map(|(id, (d, l))| (id.to_u128(), d, l))
    }

    pub fn inactive_layout(&mut self, key: u128) -> (&mut Desktop, &mut Lifecycle) {
        let (desk, life) = self.saved.entry(GUID::from_u128(key)).or_default();
        (desk, life)
    }

    pub fn on_current(&self, id: usize) -> Option<bool> {
        unsafe {
            self.api
                .as_ref()?
                .IsWindowOnCurrentVirtualDesktop(Window(id as HWND))
                .ok()
                .map(|b| b.as_bool())
        }
    }

    fn window_id(&self, id: usize) -> Option<GUID> {
        unsafe {
            self.api
                .as_ref()?
                .GetWindowDesktopId(Window(id as HWND))
                .ok()
                .filter(|g| g.to_u128() != 0)
        }
    }

    pub fn detect(&self, foreground: usize, ids: &[usize]) -> Option<GUID> {
        if !self.enabled {
            return None;
        }
        let candidate = |id: usize| {
            if eligible(id as HWND) && self.on_current(id) == Some(true) {
                self.window_id(id)
            } else {
                None
            }
        };
        // Explorer's optional hint also covers an empty desktop with no
        // application HWND. Never infer a new desktop from an empty window list.
        candidate(foreground)
            .or_else(explorer_hint)
            .or_else(|| ids.iter().copied().find_map(candidate))
    }

    pub fn switching_away(&self, id: usize) -> bool {
        // A single window moved through Task View now belongs to another
        // desktop. Only preserve the slot when its owner hasn't changed.
        self.current
            .is_some_and(|current| self.window_id(id) == Some(current))
            && self.on_current(id) == Some(false)
    }

    pub fn belongs_here(&self, id: usize) -> bool {
        if self.on_current(id) == Some(false) {
            return false;
        }
        match (self.current, self.window_id(id)) {
            (Some(active), Some(owner)) => active == owner,
            _ => true,
        }
    }

    pub fn switch(&mut self, next: GUID, desk: &mut Desktop, life: &mut Lifecycle) -> bool {
        let Some(old) = self.current.replace(next) else {
            return false;
        };
        if old == next {
            return false;
        }
        let (mut incoming, mut state) = self.saved.remove(&next).unwrap_or_default();
        std::mem::swap(desk, &mut incoming);
        std::mem::swap(life, &mut state);
        if !state.identity.is_empty() {
            self.saved.insert(old, (incoming, state));
        }
        true
    }

    pub fn forget(&mut self, id: usize) {
        self.saved.retain(|_, (desk, life)| {
            if life.identity.contains_key(&id) {
                life.forget(id, desk, false);
            }
            !life.identity.is_empty()
        });
    }

    pub fn set_width(&mut self, width: u8) {
        for (desk, _) in self.saved.values_mut() {
            desk.set_width(width);
        }
    }
}

fn explorer_hint() -> Option<GUID> {
    let mut value = GUID::default();
    let mut bytes = size_of::<GUID>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops"),
            w!("CurrentVirtualDesktop"),
            RRF_RT_REG_BINARY,
            null_mut(),
            (&mut value as *mut GUID).cast(),
            &mut bytes,
        )
    };
    (status == ERROR_SUCCESS && bytes == size_of::<GUID>() as u32 && value.to_u128() != 0)
        .then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_keeps_scrolled_stacks_expansion_and_workspace() {
        let (mut pool, mut desk, mut life) = (
            Desktops::default(),
            Desktop::default(),
            Lifecycle::default(),
        );
        let (first, second) = (GUID::from_u128(1), GUID::from_u128(2));
        let area = [0, 42, 1920, 1000];
        assert!(!pool.switch(first, &mut desk, &mut life));
        desk.command(Action::Workspace(3), false);
        for n in 1..=7 {
            life.join(n, &mut desk, 50);
        }
        desk.focus(4);
        desk.command(Action::Consume, false);
        let normal = desk.layout(area, 6);
        desk.command(Action::Maximize, false);
        let expanded = desk.layout(area, 6);
        assert_ne!(normal, expanded);
        for _ in 0..100 {
            assert!(pool.switch(second, &mut desk, &mut life));
            if life.identity.is_empty() {
                desk.command(Action::Workspace(1), false);
                life.join(8, &mut desk, 67);
            }
            assert_eq!(desk.current, 1);
            assert_eq!(desk.focused(), Some(8));
            assert!(!pool.switch(second, &mut desk, &mut life));
            assert!(pool.switch(first, &mut desk, &mut life));
            assert_eq!(desk.current, 3);
            assert_eq!(desk.focused(), Some(4));
            assert_eq!(desk.layout(area, 6), expanded);
            assert_eq!(pool.saved.len(), 1);
        }
        desk.command(Action::Maximize, false);
        assert_eq!(desk.layout(area, 6), normal);
        pool.forget(8);
        assert!(pool.saved.is_empty());
        assert!(pool.switch(second, &mut desk, &mut life));
        assert!(desk.focused().is_none());
    }

    #[test]
    fn remove_or_move_while_inactive_does_not_leave_a_duplicate_column() {
        let (mut pool, mut desk, mut life) = (
            Desktops::default(),
            Desktop::default(),
            Lifecycle::default(),
        );
        let (a, b) = (GUID::from_u128(1), GUID::from_u128(2));
        pool.switch(a, &mut desk, &mut life);
        for id in 11..=13 {
            life.join(id, &mut desk, 50);
        }
        life.bounds.insert(13, [1, 2, 400, 500]);
        pool.switch(b, &mut desk, &mut life);
        pool.forget(11);
        pool.forget(12);
        life.join(12, &mut desk, 50);
        pool.switch(a, &mut desk, &mut life);
        assert_eq!(desk.counts()[0], 1);
        assert_eq!(desk.focused(), Some(13));
        assert_eq!(life.bounds[&13], [1, 2, 400, 500]);
        assert!(!life.identity.contains_key(&12));
        pool.switch(b, &mut desk, &mut life);
        assert_eq!(desk.counts()[0], 1);
        assert_eq!(desk.focused(), Some(12));
    }

    #[test]
    #[ignore = "read-only check of the current Windows desktop"]
    fn shell_membership() {
        let mut pool = Desktops::connect();
        assert!(pool.api.is_some());
        let ids = windows();
        let active = pool
            .detect(unsafe { GetForegroundWindow() } as usize, &ids)
            .unwrap();
        pool.current = Some(active);
        let mut visible = 0;
        let mut other = 0;
        for id in ids {
            let h = id as HWND;
            if eligible(h)
                && pool.on_current(id) == Some(true)
                && let Some(owner) = pool.window_id(id)
            {
                assert_eq!(active, owner);
                assert!(pool.belongs_here(id));
                visible += 1;
            } else if attr(h, DWMWA_CLOAKED).is_some_and(|v| v & DWM_CLOAKED_SHELL != 0)
                && pool.on_current(id) == Some(false)
                && let Some(owner) = pool.window_id(id)
            {
                assert_ne!(active, owner);
                assert!(!pool.belongs_here(id));
                other += 1;
            }
        }
        println!(
            "current={visible}, other={other}, explorer matches={}",
            explorer_hint() == Some(active)
        );
        if visible == 0 {
            // On an empty desktop only Explorer can identify the current
            // desktop. Cloaked windows must not become discovery candidates.
            assert_eq!(explorer_hint(), Some(active));
            assert_eq!(pool.detect(0, &[]), Some(active));
        }
    }
}
