//! While an output is absent, clients live on a surviving output. Only
//! layout data and identity checks survive here, never a second HWND owner.
use super::*;
use lattide_workspace::SavedLayout;
use lifecycle::Lifecycle;

pub(super) struct Removed {
    layouts: Vec<(u128, SavedLayout)>,
    pub(super) cookies: HashMap<usize, usize>,
}

#[derive(Clone, Copy)]
struct Geometry {
    area: Rect,
    dpi: i32,
}

impl Geometry {
    fn project(self, r: Rect, target: Self) -> Rect {
        transfer::remap(r, self.area, target.area, self.dpi, target.dpi)
    }
}

impl Manager {
    fn geometry(&self) -> Geometry {
        Geometry {
            area: self.work_area(self.config.bar),
            dpi: self.display.dpi,
        }
    }

    fn layouts_mut(&mut self) -> impl Iterator<Item = (u128, &mut Desktop, &mut Lifecycle)> {
        let current = (self.desktops.current_id(), &mut self.desk, &mut self.life);
        std::iter::once(current).chain(self.desktops.inactive_mut())
    }

    fn layout_mut(&mut self, key: u128) -> (&mut Desktop, &mut Lifecycle) {
        if key == self.desktops.current_id() {
            (&mut self.desk, &mut self.life)
        } else {
            self.desktops.inactive_layout(key)
        }
    }

    // A tile that has never floated still defaults to its pre-management
    // rect. Project that too, without altering the guard's recovery journal.
    fn remember_native_bounds(&mut self) {
        let clients = &self.clients;
        for life in
            std::iter::once(&mut self.life).chain(self.desktops.inactive_mut().map(|(_, _, l)| l))
        {
            for id in life.identity.keys() {
                if let Some(c) = clients.get(id) {
                    life.bounds.entry(*id).or_insert(c.original.rect);
                }
            }
        }
    }

    fn reflow(&mut self, display: Display) {
        self.remember_native_bounds();
        let before = self.geometry();
        self.display = display;
        let after = self.geometry();
        for (_, _, life) in self.layouts_mut() {
            project_floats(life, before, after);
        }
        self.reset_desktop(Instant::now());
    }

    fn evacuate(&mut self, primary: &mut Manager) -> Removed {
        self.remember_native_bounds();
        let mut removed = Removed {
            layouts: Vec::new(),
            cookies: self
                .clients
                .iter()
                .map(|(&id, c)| (id, c.original.cookie))
                .collect(),
        };
        self.reset_desktop(Instant::now());
        let from = self.geometry();
        let to = primary.geometry();
        for (key, desk, life) in self.layouts_mut() {
            let saved = desk.save_layout(life.away.iter().map(|(&id, a)| (id, a.slot.clone())));
            let (target, state) = primary.layout_mut(key);
            // Rebuild temporarily absent slots against the combined strips,
            // so restoring a minimized window never replaces a local column.
            if !target.append_display(&saved) {
                continue;
            }
            project_floats(life, from, to);
            state.bounds.extend(life.bounds.drain());
            state.identity.extend(life.identity.drain());
            for (id, mut away) in life.away.drain() {
                if let Some(slot) = target.take(id) {
                    away.slot = slot;
                    state.away.insert(id, away);
                }
            }
            removed.layouts.push((key, saved));
        }
        primary.clients.extend(self.clients.drain());
        primary.remember_groups();
        removed
    }

    fn reclaim(&mut self, removed: Removed, sources: &mut [Manager]) {
        let to = self.geometry();
        for (key, layout) in removed.layouts {
            let Some(mut restored) = layout.restore() else {
                continue;
            };
            let mut incoming = Lifecycle::default();
            for row in restored.snapshot() {
                let id = row.id;
                let Some(src) = sources.iter_mut().find(|m| m.clients.contains_key(&id)) else {
                    restored.remove(id);
                    continue;
                };
                let client = &src.clients[&id];
                if removed.cookies.get(&id) != Some(&client.original.cookie)
                    || !client.original.valid()
                    || src.moving(id)
                {
                    restored.remove(id);
                    continue;
                }
                let from = src.geometry();
                let (desk, life) = src.layout_mut(key);
                let workspace = life
                    .away
                    .get(&id)
                    .map(|a| a.slot.workspace)
                    .or_else(|| desk.workspace_of(id));
                if workspace != Some(row.workspace) || !life.identity.contains_key(&id) {
                    restored.remove(id);
                    continue;
                }
                if let Some(mut away) = life.away.remove(&id) {
                    away.slot = restored.take(id).unwrap();
                    away.floating = away.floating.map(|r| from.project(r, to));
                    away.parked = true;
                    incoming.away.insert(id, away);
                }
                if let Some(bounds) = life.bounds.remove(&id) {
                    incoming.bounds.insert(id, from.project(bounds, to));
                }
                incoming
                    .identity
                    .insert(id, life.identity.remove(&id).unwrap());
                life.forget(id, desk, false);
                let mut client = src.clients.remove(&id).unwrap();
                client.display_reconnected(from.dpi, to.dpi);
                self.clients.insert(id, client);
                src.pending_focus = None;
                src.handoff.cancel();
            }
            let (desk, life) = self.layout_mut(key);
            *desk = restored;
            *life = incoming;
        }
        self.remember_groups();
    }
}

fn project_floats(life: &mut Lifecycle, from: Geometry, to: Geometry) {
    for r in life.bounds.values_mut() {
        *r = from.project(*r, to);
    }
    for a in life.away.values_mut() {
        a.floating = a.floating.map(|r| from.project(r, to));
        a.parked = true;
    }
}

impl Outputs {
    pub fn resume(&mut self, now: Instant) {
        self.scan_at = now;
        for m in &mut self.screens {
            m.reset_desktop(now);
            for a in m.life.away.values_mut() {
                // Do not adopt Windows' temporary wake-up positions.
                a.parked = true;
            }
        }
    }

    pub(super) fn rescan(&mut self, displays: Vec<Display>) {
        let active = self.screens[self.active].display.id.clone();
        // Reclaim before evacuation. A display coming back can replace the
        // fallback display during the same scan, e.g. when changing docks.
        for display in &displays {
            if self.screens.iter().any(|m| m.display.id == display.id) {
                continue;
            }
            let first = &self.screens[0];
            let mut m = Manager::on_display(
                first.config.clone(),
                self.desktop,
                display.clone(),
                first.guard.clone(),
            );
            m.desktops.align(&first.desktops);
            if let Some(removed) = self.removed.remove(&display.id) {
                m.reclaim(removed, &mut self.screens);
                for src in &mut self.screens {
                    src.remember_groups();
                }
            }
            self.screens.push(m);
        }
        let mut old = std::mem::take(&mut self.screens);
        for display in displays {
            let i = old.iter().position(|m| m.display.id == display.id).unwrap();
            let mut m = old.swap_remove(i);
            if m.display != display {
                m.reflow(display);
            }
            self.screens.push(m);
        }
        for mut retired in old {
            let mut removed = retired.evacuate(&mut self.screens[0]);
            // Do not replace an earlier home when a fallback screen also leaves.
            for previous in self.removed.values() {
                removed
                    .cookies
                    .retain(|id, cookie| previous.cookies.get(id) != Some(cookie));
            }
            if !removed.cookies.is_empty() {
                self.removed.insert(retired.display.id.clone(), removed);
            }
        }
        self.active = self
            .screens
            .iter()
            .position(|m| m.display.id == active)
            .unwrap_or(0);
    }
}
