//! Move one live client without releasing its native recovery token.
use super::*;
use lattide_control::DisplayAction::{self, *};
use lattide_workspace::Placement;

impl Outputs {
    pub fn key(&mut self, action: usize) -> bool {
        let command = match (action as u8, action >= 256) {
            (36, false) => FocusPrevious,
            (35, false) => FocusNext,
            (36, true) => MovePrevious,
            (35, true) => MoveNext,
            _ => return self.screens[self.active].key(action),
        };
        self.navigate_display(command, unsafe { GetForegroundWindow() } as usize);
        true
    }

    pub(super) fn navigate_display(&mut self, action: DisplayAction, foreground: usize) -> Outcome {
        let count = self.screens.len();
        let from = self.active;
        let to = match action {
            FocusPrevious | MovePrevious => (from + count - 1) % count,
            FocusNext | MoveNext => (from + 1) % count,
            Focus(id) | Move(id) => {
                let Some(index) = self.screens.iter().position(|m| m.display.id == id) else {
                    return Outcome::Rejected;
                };
                index
            }
        };
        if from == to {
            return Outcome::Unchanged;
        }
        if self.screens[from].drag.is_some() || self.screens[to].drag.is_some() {
            return Outcome::Rejected;
        }
        if matches!(action, MovePrevious | MoveNext | Move(_)) {
            return self.transfer(from, to, foreground, None);
        }
        self.screens[from].cancel_focus();
        let dest = &mut self.screens[to];
        dest.cancel_focus();
        self.active = to;
        if let Some(id) = dest.display_focus() {
            dest.select(id);
            if dest.last_fg == id {
                return Outcome::Applied;
            }
        } else {
            unsafe {
                SetForegroundWindow(GetShellWindow());
            }
        }
        Outcome::Accepted
    }

    pub fn handle_drag(&mut self, id: usize, begin: bool) -> bool {
        let Some(from) = self
            .screens
            .iter()
            .position(|m| m.clients.contains_key(&id))
        else {
            return false;
        };
        if !begin
            && self.screens[from].moving(id)
            && let Some(to) = self.physical(id)
            && to != from
        {
            if let Some(end) = rect(id as HWND)
                && self.screens[from].can_transfer_drag(id, end)
                && self.transfer(from, to, id, Some(end)) == Outcome::Applied
            {
                return true;
            }
            // Do not let a cancelled group drop or a workspace change save
            // the other output's coordinates as a local float position.
            let src = &mut self.screens[from];
            src.drag = None;
            if let Some(a) = src.life.away.get_mut(&id) {
                a.parked = true;
            }
            return true;
        }
        self.screens[from].handle_drag(id, begin);
        true
    }

    pub(super) fn transfer(
        &mut self,
        from: usize,
        to: usize,
        id: usize,
        drop: Option<Rect>,
    ) -> Outcome {
        let Ok([src, dst]) = self.screens.get_disjoint_mut([from, to]) else {
            return Outcome::Rejected;
        };
        if src.desktops.current_id() != dst.desktops.current_id()
            || dst.clients.contains_key(&id)
            || dst.drag.is_some()
            || !src.live_client(id)
        {
            return Outcome::Rejected;
        }
        let away = src.life.away.get(&id);
        let floating = away.and_then(|a| a.floating);
        let expanded = drop.is_none() && away.is_some_and(|a| a.expanded);
        let width =
            if let Some(a) = away {
                if a.suspended || a.slot.workspace != src.desk.current || floating.is_none() {
                    return Outcome::Rejected;
                }
                a.slot.width()
            } else if let Some(row) = src.desk.snapshot().iter().find(|w| {
                w.id == id && w.workspace == src.desk.current && (!w.tabbed || w.selected)
            }) {
                row.width
            } else {
                return Outcome::Rejected;
            };
        let mut client = src.clients.remove(&id).unwrap();
        let identity = src.life.identity.remove(&id).unwrap();
        let bounds = floating
            .or_else(|| src.life.bounds.get(&id).copied())
            .unwrap_or(client.original.rect);
        let area = dst.area();
        let bounds = match (floating, drop) {
            (Some(_), Some(r)) => session::fit_float(r, area),
            _ => remap(bounds, src.area(), area, src.display.dpi, dst.display.dpi),
        };
        // An explicit cross-display move supersedes any temporary placement.
        for removed in self.removed.values_mut() {
            removed.cookies.remove(&id);
        }
        src.drag = None;
        src.desktops.forget(id);
        src.life.forget(id, &mut src.desk, false);
        let now = Instant::now();
        client.desktop_resumed(now);
        dst.clients.insert(id, client);
        dst.life.identity.insert(id, identity);
        dst.life.bounds.insert(id, bounds);
        dst.desk.add_at(
            id,
            width,
            dst.desk.current,
            Placement::Right,
            floating.is_none(),
        );
        if floating.is_some() {
            let slot = dst.desk.take(id).unwrap();
            dst.life.away.insert(
                id,
                lifecycle::Away {
                    slot,
                    floating: Some(bounds),
                    parked: true,
                    suspended: false,
                    expanded,
                },
            );
        }
        for m in [&mut *src, &mut *dst] {
            m.cancel_focus();
            m.remember_groups();
        }
        src.render(now, true);
        // Never animate a window through unrelated monitors or reactivate
        // a previous drag if the foreground changed before the end event.
        let animate = std::mem::replace(&mut dst.animate, false);
        if drop.is_none() || unsafe { GetForegroundWindow() } as usize == id {
            self.active = to;
            dst.select(id);
        } else {
            dst.render(now, true);
        }
        dst.animate = animate;
        Outcome::Applied
    }
}

impl Manager {
    pub(super) fn remember_groups(&mut self) {
        self.life
            .groups
            .remember(&mut self.desk, &self.config.window_groups, |id| {
                let c = self.clients.get(&id)?;
                Some((&c.name, c.original.cookie))
            });
    }

    fn cancel_focus(&mut self) {
        self.pending_focus = None;
        self.handoff.cancel();
    }

    fn live_client(&self, id: usize) -> bool {
        self.life.identity.contains_key(&id)
            && self.clients.get(&id).is_some_and(|c| c.original.valid())
            && eligible(id as HWND)
            && !fullscreen(id as HWND)
    }

    fn display_focus(&self) -> Option<usize> {
        let tiled = self.desk.focused();
        let float = |id: &usize| {
            self.life.away.get(id).is_some_and(|a| {
                a.slot.workspace == self.desk.current && !a.suspended && a.floating.is_some()
            })
        };
        self.life
            .last_client
            .filter(|id| Some(*id) == tiled || float(id))
            .into_iter()
            .chain(tiled)
            .chain(self.life.last_float.filter(float))
            .chain(self.life.away.keys().copied().filter(float))
            .find(|&id| self.live_client(id))
    }
}

// Keep logical size and relative position in the free space on each axis.
pub(super) fn remap(mut r: Rect, src: Rect, dst: Rect, before: i32, after: i32) -> Rect {
    for i in 0..2 {
        let length = r[i + 2];
        let fraction = f64::from(r[i] - src[i]) / f64::from((src[i + 2] - length).max(1));
        let scaled = (f64::from(length) * f64::from(after) / f64::from(before)).round() as i32;
        r[i + 2] = scaled.clamp(1, dst[i + 2].max(1));
        r[i] =
            dst[i] + (fraction.clamp(0.0, 1.0) * f64::from(dst[i + 2] - r[i + 2])).round() as i32;
    }
    r
}

#[test]
fn mixed_dpi_and_negative_origin() {
    let a = [0, 40, 2000, 1000];
    let b = [-3000, -200, 3000, 1800];
    let r = [800, 440, 400, 200];
    let scaled = remap(r, a, b, 96, 288);
    assert_eq!(scaled, [-2100, 400, 1200, 600]);
    assert_eq!(remap(scaled, b, a, 288, 96), r);
    assert_eq!(remap(a, a, b, 96, 288), b);
}
