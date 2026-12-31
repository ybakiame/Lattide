use super::*;
use lattide_control::{Entry, Layout};
pub(super) fn placement(p: lattide_config::Placement) -> lattide_workspace::Placement {
    use lattide_config::Placement as C;
    use lattide_workspace::Placement as W;
    match p {
        C::Left => W::Left,
        C::First => W::First,
        C::Last => W::Last,
        C::Right => W::Right,
        C::Stack => W::Stack,
        C::Tab => W::Tab,
    }
}

impl Manager {
    // The switcher and control center borrow keyboard focus from the managed
    // window. Do not silently target the last tiled column behind a float.
    pub(super) fn active_client(&self) -> Option<usize> {
        let foreground = self.last_fg;
        let floating = |id: &usize| {
            self.life.away.get(id).is_some_and(|a| {
                a.slot.workspace == self.desk.current && !a.suspended && a.floating.is_some()
            })
        };
        if floating(&foreground) {
            return Some(foreground);
        }
        if !self.clients.contains_key(&foreground)
            && let Some(id) = self.life.last_client.filter(floating)
            && (self
                .bar
                .as_ref()
                .is_some_and(|bar| bar.owns_panel(pid(foreground as HWND)))
                || exe(foreground as HWND)
                    .is_some_and(|name| name.eq_ignore_ascii_case("lattide-settings.exe")))
        {
            return Some(id);
        }
        self.desk.focused()
    }

    pub(super) fn layout_snapshot(&self) -> Layout {
        let current = self.desk.current;
        let active = self.active_client();
        let mut windows: Vec<_> = self
            .desk
            .snapshot()
            .into_iter()
            .map(|r| Entry {
                id: r.id,
                instance: self.clients[&r.id].original.cookie,
                workspace: r.workspace,
                column: r.column,
                row: r.row,
                rows: r.rows,
                selected: r.selected,
                tabbed: r.tabbed,
                active: active == Some(r.id),
                expanded: r.expanded,
                width: r.width,
                ..Default::default()
            })
            .collect();
        for (&id, a) in &self.life.away {
            let minimized = unsafe { IsIconic(id as HWND) != 0 };
            if !a.suspended || minimized {
                windows.push(Entry {
                    id,
                    instance: self.clients[&id].original.cookie,
                    workspace: a.slot.workspace,
                    active: active == Some(id),
                    floating: a.floating.is_some(),
                    minimized,
                    ..Default::default()
                });
            }
        }
        windows.sort_by_key(|w| (w.workspace, w.minimized, w.floating, w.column, w.row, w.id));
        Layout {
            current,
            paused: self.paused,
            warning: self.warning,
            windows,
        }
    }
    pub(super) fn switch_layer(&mut self) {
        let float = |id: &usize| {
            self.life.away.get(id).is_some_and(|a| {
                a.slot.workspace == self.desk.current && !a.suspended && a.floating.is_some()
            })
        };
        let target = if float(&self.last_fg) {
            self.desk.focused()
        } else {
            self.life
                .last_float
                .filter(float)
                .or_else(|| self.life.away.keys().copied().filter(float).min())
        };
        if let Some(id) = target {
            self.select(id);
        }
    }
    pub(super) fn select(&mut self, id: usize) {
        if !self.life.identity.contains_key(&id)
            || !self.clients.get(&id).is_some_and(|c| c.original.valid())
        {
            return;
        }
        self.handoff.cancel();
        self.pending_focus = None;
        if let Some(a) = self.life.away.get(&id) {
            if a.suspended {
                if unsafe { IsIconic(id as HWND) != 0 } {
                    // Restore without activation. A later selection can supersede
                    // this one before the owner pumps the show request.
                    let pending = PendingFocus {
                        id,
                        cookie: self.clients[&id].original.cookie,
                        since: Instant::now(),
                        foreground: unsafe { GetForegroundWindow() } as usize,
                        input: last_input(),
                    };
                    if unsafe { ShowWindowAsync(id as HWND, SW_SHOWNOACTIVATE) != 0 } {
                        self.pending_focus = Some(pending);
                    }
                }
                return;
            }
            self.life.last_float = Some(id);
            self.desk.command(Workspace(a.slot.workspace), false);
        } else {
            self.desk.focus(id);
        }
        self.render(Instant::now(), true);
        unsafe {
            SetForegroundWindow(id as HWND);
        }
        self.last_fg = unsafe { GetForegroundWindow() } as usize;
    }
}
