use super::*;
use lattide_workspace::Slot;
use std::collections::HashMap;

pub struct Away {
    pub slot: Slot,
    pub floating: Option<Rect>,
    pub suspended: bool,
    pub(super) parked: bool,
    pub(super) expanded: bool,
}
#[derive(Default)]
pub struct Lifecycle {
    pub groups: super::regroup::Groups,
    pub away: HashMap<usize, Away>,
    pub identity: HashMap<usize, Identity>,
    pub recent: Vec<(Instant, Identity, Slot)>,
    pub bounds: HashMap<usize, Rect>,
    pub pending_focus: Option<(usize, Instant)>,
    pub last_float: Option<usize>,
    pub last_client: Option<usize>,
}
#[derive(PartialEq)]
pub struct Identity {
    pid: u32,
    class: String,
    pub(super) title: String,
}
impl Identity {
    pub fn resolve(&self, config: &Config, name: &str) -> lattide_config::ResolvedWindow {
        config.resolve_window(name, &self.title, &self.class)
    }
    pub fn read(h: HWND) -> Self {
        Self {
            pid: pid(h),
            class: class_name(h),
            title: title(h),
        }
    }
}
impl Lifecycle {
    pub fn forget(&mut self, id: usize, desk: &mut Desktop, rebuild: bool) {
        self.bounds.remove(&id);
        if self.last_client == Some(id) {
            self.last_client = None;
        }
        if self.last_float == Some(id) {
            self.last_float = None;
        }
        let slot = self
            .away
            .remove(&id)
            .map(|a| a.slot)
            .or_else(|| desk.take(id));
        if let (Some(key), Some(slot)) = (self.identity.remove(&id), slot)
            && rebuild
            && !key.title.is_empty()
            && !key.class.is_empty()
        {
            self.recent.push((Instant::now(), key, slot))
        }
    }
    #[cfg(test)]
    pub fn join(&mut self, id: usize, desk: &mut Desktop, width: u8) {
        self.attach(id, desk, Identity::read(id as HWND), |d| d.add(id, width));
    }
    pub fn attach(
        &mut self,
        id: usize,
        desk: &mut Desktop,
        key: Identity,
        insert: impl FnOnce(&mut Desktop),
    ) {
        let mut matches = self
            .recent
            .iter()
            .enumerate()
            .filter(|(_, (_, k, _))| *k == key);
        if let Some((i, _)) = matches.next()
            && matches.next().is_none()
            && !self.identity.values().any(|k| k == &key)
        {
            desk.put(id, self.recent.swap_remove(i).2);
        } else {
            insert(desk)
        }
        self.identity.insert(id, key);
    }
    /// Report the transition back into the layout, including floating clients.
    pub fn update(&mut self, id: usize, desk: &mut Desktop, c: &mut layers::Client) -> bool {
        let h = id as HWND;
        if !eligible(h) || fullscreen(h) {
            if let Some(a) = self.away.get_mut(&id) {
                if !a.suspended {
                    c.suspend();
                    a.suspended = true
                }
            } else if let Some(slot) = desk.take(id) {
                c.suspend();
                self.away.insert(
                    id,
                    Away {
                        slot,
                        floating: None,
                        suspended: true,
                        expanded: false,
                        parked: false,
                    },
                );
            }
            return false;
        }
        if let Some(key) = self.identity.get_mut(&id) {
            key.title = title(h)
        }
        if let Some(a) = self.away.get_mut(&id)
            && a.suspended
        {
            a.suspended = false;
            if a.floating.is_none() {
                let a = self.away.remove(&id).unwrap();
                desk.put(id, a.slot);
            }
            return true;
        }
        false
    }
    pub fn toggle(&mut self, id: usize, desk: &mut Desktop, c: &mut layers::Client) {
        if !eligible(id as HWND) || !c.original.valid() {
            return;
        }
        if let Some(a) = self.away.remove(&id) {
            if !a.parked
                && let Some(r) = rect(id as HWND)
            {
                self.bounds.insert(id, r);
            }
            desk.put(id, a.slot);
            desk.focus(id);
        } else if let Some(slot) = desk.take(id) {
            let r = self.bounds.get(&id).copied().unwrap_or(c.original.rect);
            self.away.insert(
                id,
                Away {
                    slot,
                    floating: Some(r),
                    suspended: false,
                    expanded: false,
                    parked: true,
                },
            );
        }
    }
}
impl Away {
    pub fn finish_drag(&mut self, end: Rect) {
        if self.floating.is_some() {
            self.expanded = false;
            self.parked = false;
            self.floating = Some(end);
        }
    }

    pub fn toggle_expand(&mut self, id: usize) {
        if !self.expanded && !self.parked {
            self.floating = rect(id as HWND).or(self.floating);
        }
        self.expanded = !self.expanded;
        self.parked = true;
    }

    pub fn render(
        &mut self,
        (current, area): (usize, Rect),
        c: &mut layers::Client,
        (config, effects): (&Config, lattide_visual_effects::Effects),
        fg: usize,
        paused: bool,
        now: Instant,
    ) -> bool {
        if self.suspended {
            return false;
        }
        let Some(mut r) = self.floating else {
            return false;
        };
        let id = c.original.id;
        let hidden = self.slot.workspace != current;
        if self.expanded {
            r = lattide_workspace::expanded_rect(area, config.gap);
        } else if !self.parked
            && let Some(live) = rect(id as HWND)
        {
            r = live;
            self.floating = Some(live);
        }
        let mut e = effects;
        e.enabled &= !paused;
        e.animation_ms = 0;
        let p = e.plan(r, fg == id, c.caps);
        // Observe free moves without sending a matching SetWindowPos back.
        if !hidden && !self.parked && !self.expanded {
            c.observe(r)
        }
        self.parked = hidden;
        c.tick(now, p, hidden, true)
    }
}
